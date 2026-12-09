#!/usr/bin/env python3
"""Source-bound, bounded Linux ASan/coverage qualification for three CSS fuzz targets.

The program is deliberately a single CI operation. It never accepts a different
target, seed, input inventory, toolchain, or resource limit from its caller.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import resource
import selectors
import shlex
import shutil
import signal
import stat
import subprocess
import sys
import tarfile
import threading
import time


SCHEMA = "css-instrumented-qualification-v2"
REPOSITORY = "joris97jansen/borrowser"
WORKFLOW = ".github/workflows/ci.yml"
NIGHTLY = "nightly-2025-12-08"
TARGET_TRIPLE = "x86_64-unknown-linux-gnu"
MANIFEST_SHA256 = "462751c231d0b3e4fd80389b4d87a0a797a1033c4d618f816de99d2f9b6f8d45"
COMPONENT_XZ = {
    "rustc": "1f0ff5adb359a82adaec1fc0860a124863789a3355f8428ea0ede50867657f1f",
    "cargo": "f95573e947e0b7b2c1e7fbff4acca7b157d4758dcde46d18b187b037e501bb99",
    "rust-std": "c30ad980a6e3926b8915e9956368e7043a2aa3ef32304e22ea6cf87f0324c064",
}
LOCK_SHA256 = {
    "Cargo.lock": "bbdbbc117b94f3a1908b6b57360d091ae8f7fe43145bd89ebf5108e400115231",
    "fuzz/Cargo.lock": "1603651bfefbbda1c42297b288c90d0debb58eb6502b1c9799cc48d093343216",
}
# Accepted AJ8 initial manifest. An intentional later corpus or lock update
# needs independent review and a deliberate edit to these constants.
INPUTS = {
    "css_tokenizer": (1873819023, {
        "basic-rule": (21, "9767e91e9d4b0334e59a1d389e9801bc6a2c5c4a5500a3c2c7915687965b2c16"),
        "empty": (1, "01ba4719c80b6fe911b091a7c05124b64eeece964e09c058ef8f9805daca546b"),
        "malformed-comment": (46, "a9077255c6152f56d3e8ea664a603aff32d90f967b15aebaa56f5c6f06e9ee1f"),
        "nested-functions": (55, "c3347b67205889ab617419c12408c00ddd21de9e9764849bc965b774cde301bd"),
        "unterminated-string": (35, "511fb2cb62538d48495eefeb491dc5f787c502b081767c58ba13e50b68bc6161"),
    }),
    "css_parser": (2718281828, {
        "at-rule-media": (71, "cf2ee6d0ea38119183054b00a51e83dc4c5a610d106c17856ca9d1277a5af24f"),
        "basic-stylesheet": (34, "8a075c92d99c61011b1f024197c39c214dfa45891ec11d16d57c087db461109e"),
        "malformed-recovery": (84, "6dc406f4cef7673eb98e2444f34b2bdcff342d92730a3466f9de775d745a6308"),
        "nested-values": (87, "eac980e45ea0e64d41b716f27336471a9bd4cd27be5918348ad7ab5bf64d4e81"),
        "selector-near-miss": (65, "bbc59d44cc26fc678ba21f727fa40996fc89c58d52ba7143bbfab61e29c65095"),
    }),
    "css_cascade": (1873819023, {
        "invalid-and-supported-mix": (98, "0891a1c1c3ed5c459e6ed2fd2ad77a3e8a7819fa9c95e36e6ba398b83c9fd6c9"),
        "matching-rules": (119, "e155f5221bdd78ac8d9ebdc60f429b0e7d93024ff54a0fa6abf7c84381fa5bac"),
        "selector-limit-trigger": (31, "951457150948f26809ee8a8c9c63b4d420f528dfd64b4b0a233e29e6d1648fdb"),
    }),
}
REGRESSION_README = {
    "css_tokenizer": "b0e3f49d0c7839d321e303de43065fde40f15fc0b412c6c473fc28f0243ab2ea",
    "css_parser": "635daa826363526b6995e49d4e7c3eb1eca8ef8c09f34d0e13065a702d49cd99",
    "css_cascade": "12f28ca05e81b3d395d6fe15676add8685bf91640015205f2bfc448f8466a406",
}
REGRESSION_INPUTS = {
    "css_tokenizer": {},
    "css_parser": {
        "discarded-rule-declaration-count":
            (45, "b101479c0e01b90c4682d1edadc2a1799a71799a5284767250f3363434b5b094"),
        "unterminated-function-brace-eof":
            (54, "77a6fd2098a8a2f2a610e732b9cb59dd627e33752a5646cd515de2539be31cb7"),
    },
    "css_cascade": {},
}
INITIAL_FREE = 8 * 1024**3
OPERATIONAL_FREE = 5 * 1024**3
COMMAND_OUTPUT = 4 * 1024**2
RUN_OUTPUT = 65536
EVIDENCE_LIMIT = 64 * 1024**2
FAILURE_INPUT_LIMIT = 32 * 1024**2
SETUP_SECONDS = 600
FETCH_SECONDS = 300
BUILD_SECONDS = 900
PROCESS_SECONDS = 90
OPERATION_SECONDS = 70 * 60  # Reserve ten minutes under the 80-minute job limit.
_UNRESOLVED_GROUPS = []
_OPERATION_STARTED = None


class QualificationFailure(Exception):
    def __init__(self, category, detail):
        super().__init__(detail)
        self.category = category


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def regular_sha256(path):
    try:
        if not stat.S_ISREG(path.lstat().st_mode):
            raise QualificationFailure("input", f"nonregular source input: {path}")
        return sha256(path)
    except OSError as error:
        raise QualificationFailure("input", f"missing source input: {path}: {error}") from error


def git(root, *args):
    result = subprocess.run(["git", "-C", str(root), *args], capture_output=True,
                            text=True, timeout=min(60, operation_remaining()), check=True)
    return result.stdout.strip()


def real_dir(path):
    try:
        mode = path.lstat().st_mode
    except OSError as error:
        raise QualificationFailure("ownership", f"not a real directory: {path}: {error}") from error
    if not stat.S_ISDIR(mode):
        raise QualificationFailure("ownership", f"not a real directory: {path}")


def reject_cargo_configs(directory):
    for parent in (directory, *directory.parents):
        for name in ("config", "config.toml"):
            candidate = parent / ".cargo" / name
            if candidate.exists() or candidate.is_symlink():
                raise QualificationFailure("toolchain", f"Cargo config prohibited: {candidate}")


def free_bytes(path):
    info = os.statvfs(path)
    return info.f_bavail * info.f_frsize


def remaining(started, limit, category):
    seconds = limit - (time.monotonic() - started)
    if seconds <= 0:
        raise QualificationFailure(category, "phase deadline exhausted")
    return seconds


def operation_remaining():
    if _OPERATION_STARTED is None:
        return OPERATION_SECONDS
    left = OPERATION_SECONDS - (time.monotonic() - _OPERATION_STARTED)
    if left <= 0:
        raise QualificationFailure("resource", "70-minute helper budget exhausted")
    return left


def source_snapshot(checkout):
    if git(checkout, "status", "--porcelain", "--untracked-files=all"):
        raise QualificationFailure("source", "checkout is not clean")
    inputs, regressions = verify_source_input_inventories(checkout)
    return {
        "sha": git(checkout, "rev-parse", "HEAD"),
        "tree": git(checkout, "rev-parse", "HEAD^{tree}"),
        "workflow_sha256": sha256(checkout / WORKFLOW),
        "locks": {name: sha256(checkout / name) for name in LOCK_SHA256},
        "inputs": inputs,
        "regression_inputs": regressions,
    }


def verify_source_input_inventories(checkout):
    """Require the complete pinned source inventories, including ignored entries."""
    inputs, regressions = {}, {}
    for parent in (checkout / "fuzz", checkout / "fuzz/corpus", checkout / "fuzz/regressions"):
        real_dir(parent)
    for target, (_, expected) in INPUTS.items():
        corpus_dir = checkout / "fuzz/corpus" / target
        regression_dir = checkout / "fuzz/regressions" / target
        real_dir(corpus_dir)
        real_dir(regression_dir)
        if {path.name for path in corpus_dir.iterdir()} != set(expected):
            raise QualificationFailure("input", f"{target}: corpus inventory changed")
        if {path.name for path in regression_dir.iterdir()} != {"README.md", *REGRESSION_INPUTS[target]}:
            raise QualificationFailure("input", f"{target}: regression inventory changed")
        readme = regression_dir / "README.md"
        if not stat.S_ISREG(readme.lstat().st_mode) or sha256(readme) != REGRESSION_README[target]:
            raise QualificationFailure("input", f"{target}: regression README changed")
        inputs[target], regressions[target] = {}, {}
        for name, (size, digest) in expected.items():
            path = corpus_dir / name
            if not stat.S_ISREG(path.lstat().st_mode) or path.stat().st_size != size or sha256(path) != digest:
                raise QualificationFailure("input", f"{target}/{name}: approved identity changed")
            inputs[target][name] = digest
        for name, (size, digest) in REGRESSION_INPUTS[target].items():
            path = regression_dir / name
            if not stat.S_ISREG(path.lstat().st_mode) or path.stat().st_size != size or sha256(path) != digest:
                raise QualificationFailure("input", f"{target}/{name}: approved regression identity changed")
            regressions[target][name] = digest
    return inputs, regressions


def git_expected_manifest(checkout):
    """Derive expected path, mode and bytes solely from the integration Git tree."""
    started = time.monotonic()
    rows = subprocess.check_output(
        ["git", "-C", str(checkout), "ls-tree", "-r", "-z", "HEAD"],
        timeout=min(60, operation_remaining()))
    entries = []
    for row in filter(None, rows.split(b"\0")):
        header, raw_name = row.split(b"\t", 1)
        mode, kind, blob = header.decode("ascii").split()
        name = raw_name.decode("utf-8", "surrogateescape")
        if kind != "blob":
            raise QualificationFailure("source", f"non-blob source entry: {name}")
        if mode not in ("100644", "100755", "120000"):
            raise QualificationFailure("source", f"unsupported Git mode: {name}")
        entries.append((name, mode, blob))
    result = subprocess.run(["git", "-C", str(checkout), "cat-file", "--batch"],
                            input="".join(blob + "\n" for _, _, blob in entries).encode("ascii"),
                            capture_output=True, timeout=min(180, operation_remaining()), check=True)
    stream = result.stdout
    offset = 0
    manifest = []
    for name, mode, blob in entries:
        remaining(started, 180, "source")
        operation_remaining()
        end = stream.find(b"\n", offset)
        if end < 0:
            raise QualificationFailure("source", "truncated Git batch header")
        header = stream[offset:end].split()
        if len(header) != 3 or header[:2] != [blob.encode("ascii"), b"blob"]:
            raise QualificationFailure("source", f"Git batch identity mismatch: {name}")
        size = int(header[2])
        data = stream[end + 1:end + 1 + size]
        offset = end + 1 + size
        if len(data) != size or stream[offset:offset + 1] != b"\n":
            raise QualificationFailure("source", f"truncated Git blob: {name}")
        offset += 1
        if hashlib.sha1(b"blob " + str(len(data)).encode() + b"\0" + data).hexdigest() != blob:
            raise QualificationFailure("source", f"Git blob object mismatch: {name}")
        manifest.append({"path": name, "mode": mode, "git_blob": blob,
                         "sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data)})
    if offset != len(stream):
        raise QualificationFailure("source", "unexpected Git batch output")
    return manifest


def export_manifest(source, checkout):
    manifest = git_expected_manifest(checkout)
    verify_export(source, manifest)
    return manifest


def verify_export(source, manifest):
    started = time.monotonic()
    actual = {}
    for directory, dirs, files in os.walk(source, followlinks=False):
        for entry in list(dirs) + files:
            remaining(started, 180, "source")
            operation_remaining()
            path = Path(directory) / entry
            name = path.relative_to(source).as_posix()
            kind = path.lstat().st_mode
            if stat.S_ISLNK(kind):
                mode = "120000"
                data = os.readlink(path).encode("utf-8", "surrogateescape")
                if entry in dirs:
                    dirs.remove(entry)
            elif stat.S_ISDIR(kind):
                continue
            elif stat.S_ISREG(kind):
                mode = "100755" if kind & 0o111 else "100644"
                data = path.read_bytes()
            else:
                raise QualificationFailure("source", f"nonregular exported source: {name}")
            actual[name] = (mode, hashlib.sha256(data).hexdigest(), len(data))
    expected = {row["path"]: (row["mode"], row["sha256"], row["bytes"]) for row in manifest}
    if actual != expected:
        raise QualificationFailure("source", "exported source bytes/modes changed")


def preflight(checkout, environ):
    """Return the exact integration/workflow identity or reject drift."""
    if sys.platform != "linux" or os.uname().machine != "x86_64":
        raise QualificationFailure("platform", "native Linux x86-64 required")
    if environ.get("GITHUB_REPOSITORY") != REPOSITORY:
        raise QualificationFailure("source", "repository identity mismatch")
    if environ.get("GITHUB_EVENT_NAME") not in ("pull_request", "push"):
        raise QualificationFailure("source", "unsupported event")
    if not re.fullmatch(r"[0-9a-f]{40}", environ.get("GITHUB_SHA", "")):
        raise QualificationFailure("source", "missing integration SHA")
    workflow_ref = environ.get("GITHUB_WORKFLOW_REF", "")
    if (workflow_ref.count("@") != 1 or
            workflow_ref.split("@", 1)[0] != REPOSITORY + "/" + WORKFLOW or
            not workflow_ref.split("@", 1)[1]):
        raise QualificationFailure("workflow", "executing workflow ref mismatch")
    workflow_sha = environ.get("GITHUB_WORKFLOW_SHA", "")
    if not re.fullmatch(r"[0-9a-f]{40}", workflow_sha):
        raise QualificationFailure("workflow", "missing executing workflow SHA")
    for name in ("GITHUB_RUN_ID", "GITHUB_RUN_ATTEMPT"):
        if not environ.get(name, "").isdigit() or int(environ[name]) < 1:
            raise QualificationFailure("source", f"missing {name}")
    forbidden = ("RUST", "CARGO_", "LIBFUZZER_", "CUSTOM_LIBFUZZER_", "ASAN_", "LSAN_",
                 "UBSAN_", "TSAN_", "MSAN_", "LLVM_PROFILE_", "CC", "CXX", "CFLAGS",
                 "CPPFLAGS", "LDFLAGS", "AR", "RANLIB", "LD", "LIBRARY_PATH",
                 "CPATH", "C_INCLUDE_PATH", "CPLUS_INCLUDE_PATH")
    for name, value in environ.items():
        if value and (name.startswith(forbidden) or name in ("RUSTC", "RUSTDOC", "RUSTDOCFLAGS")):
            raise QualificationFailure("toolchain", f"conflicting {name}")
    if environ.get("RUNNER_OS") != "Linux" or environ.get("RUNNER_ARCH") != "X64":
        raise QualificationFailure("platform", "hosted Linux X64 runner identity missing")
    if (not environ.get("RUNNER_TEMP") or
            not environ.get("ImageOS", "").startswith("ubuntu24") or
            not environ.get("ImageVersion")):
        raise QualificationFailure("platform", "hosted runner image identity missing")
    checkout = checkout.resolve(strict=True)
    real_dir(checkout)
    reject_cargo_configs(checkout)
    identity = source_snapshot(checkout)
    if identity["sha"] != environ["GITHUB_SHA"]:
        raise QualificationFailure("source", "checkout is not integration SHA")
    workflow_blob = subprocess.check_output(
        ["git", "-C", str(checkout), "show", f"{workflow_sha}:{WORKFLOW}"], timeout=60)
    if workflow_blob != (checkout / WORKFLOW).read_bytes():
        raise QualificationFailure("workflow", "executed workflow differs from integration workflow")
    if environ["GITHUB_EVENT_NAME"] == "pull_request":
        head, base = environ.get("PR_HEAD_SHA", ""), environ.get("PR_BASE_SHA", "")
        if git(checkout, "show", "-s", "--format=%P", "HEAD") != base + " " + head:
            raise QualificationFailure("source", "PR integration parents mismatch")
    if identity["locks"] != LOCK_SHA256:
        raise QualificationFailure("dependency", "approved lockfile identity changed")
    return {
        **identity, "repository": REPOSITORY, "event": environ["GITHUB_EVENT_NAME"],
        "run_id": environ["GITHUB_RUN_ID"], "attempt": environ["GITHUB_RUN_ATTEMPT"],
        "pr_head": environ.get("PR_HEAD_SHA", ""), "pr_base": environ.get("PR_BASE_SHA", ""),
        "workflow_ref": environ["GITHUB_WORKFLOW_REF"], "workflow_sha": workflow_sha,
        "workflow_blob": git(checkout, "rev-parse", f"{workflow_sha}:{WORKFLOW}"),
        "runner": {key: environ[key] for key in ("RUNNER_OS", "RUNNER_ARCH", "ImageOS", "ImageVersion")},
        "host": {"sysname": os.uname().sysname, "release": os.uname().release,
                 "machine": os.uname().machine},
    }


def prepare(checkout, root):
    """Export only the tested commit; all writable resources remain beneath root."""
    phase_started = time.monotonic()
    for name in ("source", "cargo-home", "tools", "tool-build", "target",
                 "corpus", "regressions", "artifacts", "tmp"):
        path = root / name
        if path.exists() or path.is_symlink():
            raise QualificationFailure("ownership", f"preexisting owned path: {path}")
        path.mkdir()
    reject_cargo_configs(root / "source")
    archive = root / "tmp/source.tar"
    receipt = run_command(["git", "-C", str(checkout), "archive", "--format=tar",
                           "-o", str(archive), "HEAD"], root, {}, 120, COMMAND_OUTPUT, root)
    require_command(receipt, "source")
    with tarfile.open(archive) as bundle:
        for member in bundle:
            remaining(phase_started, 300, "source")
            operation_remaining()
            if free_bytes(root) < OPERATIONAL_FREE:
                raise QualificationFailure("resource", "disk below 5 GiB during source extraction")
            parts = Path(member.name).parts
            if member.name.startswith("/") or ".." in parts or not parts:
                raise QualificationFailure("source", "unsafe archived path")
            destination = root / "source" / member.name
            if not destination.parent.resolve().is_relative_to((root / "source").resolve()):
                raise QualificationFailure("source", "archive destination escapes source")
            if member.isdir():
                destination.mkdir(parents=True, exist_ok=True)
            elif member.isfile():
                destination.parent.mkdir(parents=True, exist_ok=True)
                stream = bundle.extractfile(member)
                if stream is None:
                    raise QualificationFailure("source", "missing archive member")
                with destination.open("wb") as target:
                    shutil.copyfileobj(stream, target)
                destination.chmod(member.mode & 0o777)
            elif member.issym():
                destination.parent.mkdir(parents=True, exist_ok=True)
                if Path(member.linkname).is_absolute():
                    raise QualificationFailure("source", "unsafe archive symlink")
                destination.symlink_to(member.linkname)
            else:
                raise QualificationFailure("source", "unsupported archive entry")
    # No symlink may escape the exported source.
    for path in (root / "source").rglob("*"):
        if path.is_symlink() and not path.resolve().is_relative_to((root / "source").resolve()):
            raise QualificationFailure("source", "exported symlink escapes source")
    return {"archive_sha256": sha256(archive), "source": str(root / "source"),
            "archive_bytes": archive.stat().st_size,
            "archive_command": receipt,
            "manifest": export_manifest(root / "source", checkout)}


def run_command(argv, cwd, environ, deadline, output_limit, root):
    """Bound one owned process group, output, elapsed time and sampled free space."""
    if operation_remaining() <= 12:
        raise QualificationFailure("resource", "insufficient helper budget for owned cleanup")
    deadline = min(deadline, operation_remaining() - 12)
    if free_bytes(root) < OPERATIONAL_FREE:
        raise QualificationFailure("resource", "disk below 5 GiB before command")
    started = time.monotonic()
    process = None
    streams = [bytearray(), bytearray()]
    selector = None
    failure = None
    disk_samples = []
    next_sample = started
    interruption = None
    signal_requested = []
    previous_mask = None
    previous_handlers = {sig: signal.getsignal(sig) for sig in (signal.SIGINT, signal.SIGTERM)}

    def interrupted(signum, _frame):
        # Record asynchronously, then let the owned loop enter cleanup. Raising
        # from a handler could interrupt the cleanup's own finally block.
        signal_requested.append(signum)

    try:
        for sig in previous_handlers:
            signal.signal(sig, interrupted)
        previous_mask = signal.pthread_sigmask(signal.SIG_BLOCK, set(previous_handlers))
        process = subprocess.Popen(argv, cwd=cwd, env=environ, stdout=subprocess.PIPE,
                                   stderr=subprocess.PIPE, start_new_session=True)
        signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
        previous_mask = None
        selector = selectors.DefaultSelector()
        for index, pipe in enumerate((process.stdout, process.stderr)):
            os.set_blocking(pipe.fileno(), False)
            selector.register(pipe, selectors.EVENT_READ, index)
        while selector.get_map() or not _leader_exited(process):
            now = time.monotonic()
            if signal_requested:
                failure = f"interrupted: signal {signal_requested[0]}"
                break
            if now >= next_sample:
                free = free_bytes(root)
                disk_samples.append({"seconds": round(now - started, 3), "free_bytes": free})
                next_sample = now + 1
                if free < OPERATIONAL_FREE:
                    failure = "low-disk"
                    break
            if now - started >= deadline:
                failure = "deadline"
                break
            for key, _ in selector.select(0.1):
                data = os.read(key.fd, 8192)
                if not data:
                    selector.unregister(key.fileobj)
                    key.fileobj.close()
                    continue
                stream = streams[key.data]
                if len(stream) + len(data) > output_limit:
                    stream.extend(data[:max(0, output_limit - len(stream))])
                    failure = "output-limit"
                    break
                stream.extend(data)
            if failure:
                break
    except BaseException as error:
        interruption = error
        failure = f"{getattr(error, 'category', type(error).__name__)}: {error}"
    finally:
        # Keep both cancellation signals blocked until the AJ5 group cleanup
        # has finished. A second interruption must not release cleanup authority.
        signals = set(previous_handlers)
        mask_at_cleanup = signal.pthread_sigmask(signal.SIG_BLOCK, signals)
        restore_mask = previous_mask if previous_mask is not None else mask_at_cleanup
        try:
            if selector is not None:
                try:
                    selector.close()
                except BaseException as error:
                    failure = failure or f"selector cleanup: {error}"
            cleanup = {"leader_reaped": True, "verified_absent": True,
                       "failure": None, "no_child": True}
            if process is not None:
                # The unreaped leader pins its PID/PGID until this cleanup.
                try:
                    cleanup = _cleanup_group(process)
                except BaseException as error:
                    cleanup = {"pgid": process.pid, "leader_reaped": False,
                               "verified_absent": False, "failure": str(error)}
                if not cleanup.get("verified_absent"):
                    _UNRESOLVED_GROUPS.append({"pgid": process.pid, "argv": argv,
                                               "cleanup": cleanup})
                for pipe in (process.stdout, process.stderr):
                    if not pipe.closed:
                        pipe.close()
            pending = signals.intersection(signal.sigpending())
            for signum in pending:
                signal.sigwait({signum})
                failure = failure or f"interrupted: signal {signum} during cleanup"
            if signal_requested:
                failure = failure or f"interrupted: signal {signal_requested[0]}"
        finally:
            for sig, handler in previous_handlers.items():
                signal.signal(sig, handler)
            signal.pthread_sigmask(signal.SIG_SETMASK, restore_mask)
    return {"argv": argv, "exit": process.returncode if process is not None else None,
            "failure": failure,
            "cleanup": cleanup, "seconds": time.monotonic() - started,
            "interruption": (type(interruption).__name__ if interruption else
                             "Signal" if signal_requested else None),
            "stdout": bytes(streams[0]).decode("utf-8", "replace"),
            "stderr": bytes(streams[1]).decode("utf-8", "replace"),
            "disk_samples": disk_samples}


def _load_supervisor(source):
    namespace = {"__name__": "source_bound_aj5_supervisor", "__file__": str(source)}
    exec(compile(source.read_bytes(), str(source), "exec"), namespace)
    return namespace


_SUPERVISOR = None


def _leader_exited(process):
    return _SUPERVISOR["leader_exited"](process)


def _cleanup_group(process):
    status, receipt = _SUPERVISOR["cleanup_group"](process)
    process.returncode = status
    return receipt


def require_command(receipt, category):
    if (receipt["exit"] != 0 or receipt["failure"] or
            not receipt["cleanup"]["verified_absent"] or
            not receipt["cleanup"]["leader_reaped"] or
            receipt["cleanup"].get("failure")):
        raise QualificationFailure(category, f"command failed: {receipt['argv']}: {receipt['failure'] or receipt['exit']}")


def bootstrap_environment_identity(env):
    return {**{key: env.get(key) for key in ("CARGO_HOME", "RUSTUP_HOME",
                                             "RUSTUP_TOOLCHAIN", "RUSTC")},
            "PATH_PREFIX": env["PATH"].split(os.pathsep)[0]}


def private_environment_identity(env):
    return {**{key: env[key] for key in
               ("CARGO_HOME", "RUSTUP_HOME", "CARGO_TARGET_DIR", "CARGO_NET_OFFLINE",
                "RUSTUP_TOOLCHAIN", "RUSTC", "CC", "CXX",
                "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER")},
            "PATH_PREFIX": env["PATH"].split(os.pathsep)[:2]}


def hosted_rustup_env(root, rustup):
    """Use the selected installed Rustup's Cargo home before private Cargo exists."""
    executable = Path(rustup).resolve(strict=True)
    if (executable.name != "rustup" or executable.parent.name != "bin" or
            not executable.is_file() or not os.access(executable, os.X_OK)):
        raise QualificationFailure("toolchain", "hosted Rustup executable identity invalid")
    cargo_home = executable.parent.parent
    real_dir(cargo_home)
    real_dir(executable.parent)
    if cargo_home.is_relative_to(root) or cargo_home == root or not (
            cargo_home / "bin/rustup").samefile(executable):
        raise QualificationFailure("toolchain", "hosted Cargo home does not own Rustup")
    env = {key: os.environ[key] for key in ("HOME", "LANG", "LC_ALL", "TZ", "SSL_CERT_FILE",
                                           "SSL_CERT_DIR", "PATH") if key in os.environ}
    env.update(CARGO_HOME=str(cargo_home), CARGO_TERM_COLOR="never", TMPDIR=str(root / "tmp"),
               PATH=str(executable.parent) + os.pathsep + env.get("PATH", "/usr/bin:/bin"))
    return str(executable), str(cargo_home), env


def verify_tools(root, evidence, setup_started):
    """Verify approved manifest, installed nightly and mutable host tools."""
    dist = "https://static.rust-lang.org/dist/2025-12-08/channel-rust-nightly.toml"
    for suffix in ("", ".sha256"):
        output = root / "tmp" / ("channel-rust-nightly.toml" + suffix)
        receipt = run_command(["curl", "--fail", "--location", "--max-time", "120",
                               "--max-filesize", "2097152", dist + suffix,
                               "-o", str(output)], root, {},
                              min(130, remaining(setup_started, SETUP_SECONDS, "toolchain")),
                              COMMAND_OUTPUT, root)
        evidence["commands"].append(receipt)
        require_command(receipt, "toolchain")
        if output.stat().st_size > 2 * 1024 * 1024:
            raise QualificationFailure("resource-integrity", "nightly manifest download exceeds bound")
    manifest = root / "tmp/channel-rust-nightly.toml"
    official = (root / "tmp/channel-rust-nightly.toml.sha256").read_text().split()[0]
    if official != MANIFEST_SHA256 or sha256(manifest) != MANIFEST_SHA256:
        raise QualificationFailure("toolchain", "nightly manifest digest mismatch")
    import tomllib
    data = tomllib.loads(manifest.read_text())
    for package, expected in COMPONENT_XZ.items():
        actual = data["pkg"][package]["target"][TARGET_TRIPLE]["xz_hash"]
        if actual != expected:
            raise QualificationFailure("toolchain", f"{package} component checksum mismatch")
    for suffix in ("", ".sha256"):
        source = root / "tmp" / ("channel-rust-nightly.toml" + suffix)
        source.replace(root / "evidence" / source.name)
    rustup = shutil.which("rustup")
    if rustup is None:
        raise QualificationFailure("toolchain", "host rustup unavailable")
    rustup, host_cargo_home, install_env = hosted_rustup_env(root, rustup)
    home_receipt = run_command([rustup, "show", "home"], root, install_env,
                               min(30, remaining(setup_started, SETUP_SECONDS, "toolchain")),
                               COMMAND_OUTPUT, root)
    home_receipt["selected_environment"] = bootstrap_environment_identity(install_env)
    evidence["commands"].append(home_receipt)
    require_command(home_receipt, "toolchain")
    rustup_home = Path(home_receipt["stdout"].strip())
    if (not rustup_home.is_absolute() or not rustup_home.exists() or
            rustup_home.is_relative_to(root)):
        raise QualificationFailure("toolchain", "hosted Rustup home identity missing")
    real_dir(rustup_home)
    install_env["RUSTUP_HOME"] = str(rustup_home)
    receipt = run_command([rustup, "toolchain", "install", NIGHTLY, "--profile", "minimal",
                           "--target", TARGET_TRIPLE, "--no-self-update"], root, install_env,
                          remaining(setup_started, SETUP_SECONDS, "toolchain"),
                          COMMAND_OUTPUT, root)
    receipt["selected_environment"] = bootstrap_environment_identity(install_env)
    evidence["commands"].append(receipt)
    require_command(receipt, "toolchain")
    binary = {}
    for name in ("rustc", "cargo"):
        receipt = run_command([rustup, "which", name, "--toolchain", NIGHTLY], root, install_env,
                              min(30, remaining(setup_started, SETUP_SECONDS, "toolchain")),
                              COMMAND_OUTPUT, root)
        receipt["selected_environment"] = bootstrap_environment_identity(install_env)
        evidence["commands"].append(receipt)
        require_command(receipt, "toolchain")
        path = Path(receipt["stdout"].strip())
        if not path.is_absolute() or not path.is_file() or not os.access(path, os.X_OK):
            raise QualificationFailure("toolchain", f"missing installed {name}")
        binary[name] = str(path.resolve(strict=True))
    binary["rustup"] = rustup
    binary["rustup_home"] = str(rustup_home)
    binary["host_cargo_home"] = host_cargo_home
    for name in ("clang", "clang++", "nm", "readelf"):
        found = shutil.which(name)
        if found is None:
            raise QualificationFailure("toolchain", f"missing {name}")
        binary[name] = str(Path(found).resolve())
    versions = {}
    for name, argv, marker in (("rustc", [binary["rustc"], "--version", "--verbose"], "1.94.0-nightly (ba2142a19 2025-12-07)"),
                               ("cargo", [binary["cargo"], "-Vv"], "cargo"),
                               ("rustup", [rustup, "--version"], "rustup"),
                               ("components", [rustup, "component", "list", "--installed", "--toolchain", NIGHTLY], "rustc"),
                               ("target", [rustup, "target", "list", "--installed", "--toolchain", NIGHTLY], TARGET_TRIPLE),
                               ("clang", [binary["clang"], "--version"], "clang"),
                               ("clang++", [binary["clang++"], "--version"], "clang"),
                               ("nm", [binary["nm"], "--version"], "GNU"),
                               ("readelf", [binary["readelf"], "--version"], "GNU")):
        receipt = run_command(argv, root, install_env,
                              min(30, remaining(setup_started, SETUP_SECONDS, "toolchain")),
                              COMMAND_OUTPUT, root)
        receipt["selected_environment"] = bootstrap_environment_identity(install_env)
        evidence["commands"].append(receipt)
        require_command(receipt, "toolchain")
        if marker not in receipt["stdout"]:
            raise QualificationFailure("toolchain", f"missing required tool/version: {argv}")
        versions[name] = receipt["stdout"]
    if "host: " + TARGET_TRIPLE not in versions["rustc"] or "LLVM version:" not in versions["rustc"]:
        raise QualificationFailure("toolchain", "Rust host or LLVM identity mismatch")
    components = set(versions["components"].splitlines())
    for component in COMPONENT_XZ:
        if component + "-" + TARGET_TRIPLE not in components:
            raise QualificationFailure("toolchain", f"missing installed component: {component}")
    test_cpp = root / "tmp/cxx17.cc"
    test_cpp.write_text("#include <optional>\nint main() { std::optional<int> value{1}; return *value-1; }\n")
    receipt = run_command([binary["clang++"], "-std=c++17", "-fsyntax-only", str(test_cpp)], root, install_env,
                          min(30, remaining(setup_started, SETUP_SECONDS, "toolchain")),
                          COMMAND_OUTPUT, root)
    receipt["selected_environment"] = bootstrap_environment_identity(install_env)
    evidence["commands"].append(receipt)
    require_command(receipt, "toolchain")
    binary["cargo_fuzz"] = str(root / "tools/bin/cargo-fuzz")
    binary["hashes"] = {name: sha256(Path(path)) for name, path in binary.items()
                        if name not in ("cargo_fuzz", "rustup_home", "host_cargo_home", "hashes")}
    binary["versions"] = versions
    return binary


def controlled_env(root, tools):
    if (not Path(tools["cargo"]).is_absolute() or
            not Path(tools["rustc"]).is_absolute() or
            not Path(tools["rustup_home"]).is_absolute()):
        raise QualificationFailure("toolchain", "verified private Cargo tools missing")
    env = {key: os.environ[key] for key in ("HOME", "LANG", "LC_ALL", "TZ", "SSL_CERT_FILE",
                                           "SSL_CERT_DIR", "PATH") if key in os.environ}
    env.update(CARGO_HOME=str(root / "cargo-home"), CARGO_TARGET_DIR=str(root / "target"),
               CARGO_TERM_COLOR="never", RUSTUP_TOOLCHAIN=NIGHTLY,
               TMPDIR=str(root / "tmp"),
               CARGO_NET_OFFLINE="false", RUSTC=tools["rustc"],
               CC=tools.get("clang", ""), CXX=tools.get("clang++", ""),
               CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=tools.get("clang", ""),
               PATH=str(root / "tools/bin") + os.pathsep + str(Path(tools["cargo"]).parent) +
                    os.pathsep + env.get("PATH", "/usr/bin:/bin"))
    env["RUSTUP_HOME"] = tools["rustup_home"]
    return env


def install_cargo_fuzz(root, tools, evidence, setup_started):
    env = controlled_env(root, tools)
    env["CARGO_TARGET_DIR"] = str(root / "tool-build")
    receipt = run_command([tools["cargo"], "install", "cargo-fuzz", "--version", "=0.13.1",
                           "--locked", "--root", str(root / "tools")], root / "source", env,
                          remaining(setup_started, SETUP_SECONDS, "toolchain"),
                          COMMAND_OUTPUT, root)
    receipt["selected_environment"] = private_environment_identity(env)
    evidence["commands"].append(receipt)
    require_command(receipt, "dependency")
    if time.monotonic() - setup_started > SETUP_SECONDS:
        raise QualificationFailure("toolchain", "combined tool setup exceeded 10 minutes")
    cache = list((root / "cargo-home/registry/cache").glob("*/cargo-fuzz-0.13.1.crate"))
    if len(cache) != 1:
        raise QualificationFailure("dependency", "cargo-fuzz package cache missing or ambiguous")
    with tarfile.open(cache[0], "r:gz") as bundle:
        locks = [member for member in bundle if member.name == "cargo-fuzz-0.13.1/Cargo.lock"]
        if len(locks) != 1:
            raise QualificationFailure("dependency", "cargo-fuzz packaged lockfile missing")
        stream = bundle.extractfile(locks[0])
        if stream is None:
            raise QualificationFailure("dependency", "cargo-fuzz packaged lockfile unreadable")
        packaged_lock_sha256 = hashlib.sha256(stream.read()).hexdigest()
    return {"registry_package_sha256": sha256(cache[0]),
            "packaged_lock_sha256": packaged_lock_sha256}


def fetch_locked(root, tools, evidence):
    env = controlled_env(root, tools)
    # Cargo metadata may write compiler-information caches. Keep all preparation
    # outside the initially empty instrumented target directory.
    env["CARGO_TARGET_DIR"] = str(root / "tool-build")
    fetch_started = time.monotonic()
    for argv in ([tools["cargo_fuzz"], "--version"],
                 [tools["cargo"], "fetch", "--manifest-path", str(root / "source/fuzz/Cargo.toml"),
                  "--target", TARGET_TRIPLE, "--locked"]):
        receipt = run_command(argv, root / "source", env,
                              remaining(fetch_started, FETCH_SECONDS, "dependency"),
                              COMMAND_OUTPUT, root)
        receipt["selected_environment"] = private_environment_identity(env)
        evidence["commands"].append(receipt)
        require_command(receipt, "dependency")
    if "0.13.1" not in evidence["commands"][-2]["stdout"]:
        raise QualificationFailure("dependency", "cargo-fuzz version mismatch")
    env["CARGO_NET_OFFLINE"] = "true"
    receipt = run_command([tools["cargo"], "metadata", "--manifest-path",
                           str(root / "source/fuzz/Cargo.toml"), "--offline", "--locked",
                           "--filter-platform", TARGET_TRIPLE, "--format-version", "1"], root / "source", env,
                          remaining(fetch_started, FETCH_SECONDS, "dependency"),
                          COMMAND_OUTPUT, root)
    receipt["selected_environment"] = private_environment_identity(env)
    evidence["commands"].append(receipt)
    require_command(receipt, "dependency")
    closure = json.loads(receipt["stdout"])
    resolved_ids = {node.get("id") for node in closure.get("resolve", {}).get("nodes", [])}
    if (not resolved_ids or
            not any(package.get("name") == "libfuzzer-sys" and package.get("version") == "0.4.12"
                    and package.get("id") in resolved_ids for package in closure.get("packages", []))):
        raise QualificationFailure("dependency", "locked offline dependency closure incomplete")
    receipt["stdout_sha256"] = hashlib.sha256(receipt["stdout"].encode()).hexdigest()
    receipt["stdout"] = "<validated full dependency closure>"
    if time.monotonic() - fetch_started > FETCH_SECONDS:
        raise QualificationFailure("dependency", "locked preparation exceeded 5 minutes")
    hashes = {name: sha256(root / "source" / name) for name in LOCK_SHA256}
    if hashes != LOCK_SHA256:
        raise QualificationFailure("dependency", "locked preparation changed approved lockfile")
    if any((root / "cargo-home" / name).exists() for name in ("config", "config.toml")):
        raise QualificationFailure("toolchain", "private Cargo home gained configuration")
    return {"locks": hashes, "cargo_fuzz_sha256": sha256(Path(tools["cargo_fuzz"])),
            "resolved_packages": len(closure["packages"]), "resolved_nodes": len(closure["resolve"]["nodes"]),
            "environment": {key: env[key] for key in ("CARGO_HOME", "CARGO_TARGET_DIR",
                                                        "RUSTUP_TOOLCHAIN", "CARGO_NET_OFFLINE")}}


def copy_inputs(root):
    manifest = {}
    for target, (_, expected) in INPUTS.items():
        corpus = root / "corpus" / target
        corpus.mkdir()
        for name, (size, digest) in expected.items():
            source = root / "source/fuzz/corpus" / target / name
            if (not stat.S_ISREG(source.lstat().st_mode) or
                    source.stat().st_size != size or sha256(source) != digest):
                raise QualificationFailure("input", f"{target}/{name}: exported input drift")
            copy = corpus / name
            shutil.copyfile(source, copy)
            if (not stat.S_ISREG(copy.lstat().st_mode) or
                    copy.stat().st_size != size or sha256(copy) != digest):
                raise QualificationFailure("input", f"{target}/{name}: copied input drift")
        regressions = REGRESSION_INPUTS[target]
        if len(expected) + len(regressions) >= 128:
            raise QualificationFailure("input", f"{target}: too many initial inputs")
        regression_dir = root / "regressions" / target
        regression_dir.mkdir()
        for name, (size, digest) in regressions.items():
            source = root / "source/fuzz/regressions" / target / name
            if not stat.S_ISREG(source.lstat().st_mode) or source.stat().st_size != size or sha256(source) != digest:
                raise QualificationFailure("input", f"{target}/{name}: exported regression drift")
            copy = regression_dir / name
            shutil.copyfile(source, copy)
            if not stat.S_ISREG(copy.lstat().st_mode) or copy.stat().st_size != size or sha256(copy) != digest:
                raise QualificationFailure("input", f"{target}/{name}: copied regression drift")
        manifest[target] = {"count": len(expected),
                            "entries": {name: {"bytes": size, "sha256": digest}
                                        for name, (size, digest) in expected.items()},
                            "regression_count": len(regressions),
                            "regressions": {name: {"bytes": size, "sha256": digest}
                                            for name, (size, digest) in regressions.items()},
                            "effective_count": len(expected) + len(regressions),
                            "excluded": ["README.md"]}
    return manifest


def verify_run_inputs(root, target, *, allow_generated=False):
    """Verify owned execution directories and the exact pinned input baseline."""
    marker = root / ".css-instrumented-owned"
    real_dir(root)
    try:
        owned = stat.S_ISREG(marker.lstat().st_mode) and marker.read_text() == SCHEMA + "\n"
    except OSError as error:
        raise QualificationFailure("ownership", "operation ownership marker missing") from error
    if not owned:
        raise QualificationFailure("ownership", "operation ownership marker missing")
    paths = {"root": root, "corpus_root": root / "corpus",
             "regressions_root": root / "regressions",
             "corpus": root / "corpus" / target,
             "regressions": root / "regressions" / target}
    for path in paths.values():
        real_dir(path)
    identities = {name: {"device": path.stat().st_dev, "inode": path.stat().st_ino}
                  for name, path in paths.items()}
    expected_corpus = INPUTS[target][1]
    expected_regressions = REGRESSION_INPUTS[target]
    corpus_names = {path.name for path in paths["corpus"].iterdir()}
    regression_names = {path.name for path in paths["regressions"].iterdir()}
    if (not set(expected_corpus).issubset(corpus_names) or
            (not allow_generated and corpus_names != set(expected_corpus))):
        raise QualificationFailure("input", f"{target}: initial corpus inventory changed")
    if regression_names != set(expected_regressions):
        raise QualificationFailure("input", f"{target}: copied regression inventory changed")
    def checked_rows(directory, expected, label):
        rows = {}
        for name, (size, digest) in expected.items():
            path = directory / name
            if (not stat.S_ISREG(path.lstat().st_mode) or
                    path.stat().st_size != size or sha256(path) != digest):
                raise QualificationFailure("input", f"{target}/{name}: copied {label} changed")
            rows[name] = {"bytes": size, "sha256": digest}
        return rows
    corpus = checked_rows(paths["corpus"], expected_corpus, "seed")
    regressions = checked_rows(paths["regressions"], expected_regressions, "regression")
    generated = []
    for name in sorted(corpus_names - set(expected_corpus)):
        path = paths["corpus"] / name
        if not stat.S_ISREG(path.lstat().st_mode) or path.stat().st_size > 4096:
            raise QualificationFailure("input", f"{target}: invalid generated corpus entry")
        generated.append({"name": name, "bytes": path.stat().st_size,
                          "sha256": sha256(path)})
    directories = [str(paths["corpus"])]
    if expected_regressions:
        directories.append(str(paths["regressions"]))
    return {"directories": directories, "directory_identities": identities,
            "corpus": corpus, "regressions": regressions,
            "effective_count": len(corpus) + len(regressions),
            "generated_corpus": generated}


def build(root, tools, target, evidence):
    if target == "css_tokenizer" and any((root / "target").iterdir()):
        raise QualificationFailure("build", "first build target directory is not empty")
    env = controlled_env(root, tools)
    env["CARGO_NET_OFFLINE"] = "true"
    env["RUSTC"] = tools["rustc"]
    argv = [tools["cargo"], "fuzz", "build", target, "--fuzz-dir", str(root / "source/fuzz"),
            "--target-dir", str(root / "target"), "--target", TARGET_TRIPLE,
            "--sanitizer", "address", "--debug-assertions", "--verbose"]
    receipt = run_command(argv, root / "source", env, BUILD_SECONDS, COMMAND_OUTPUT, root)
    command_evidence = {key: value for key, value in receipt.items()
                        if key not in ("stdout", "stderr")}
    command_evidence["compiler_log_sha256"] = hashlib.sha256(
        (receipt["stdout"] + receipt["stderr"]).encode()).hexdigest()
    command_evidence["selected_environment"] = private_environment_identity(env)
    if receipt["exit"] != 0 or receipt["failure"]:
        command_evidence["diagnostic_tail"] = (receipt["stdout"] + receipt["stderr"])[-16384:]
    evidence["commands"].append(command_evidence)
    require_command(receipt, "build")
    binary = root / "target" / TARGET_TRIPLE / "release" / target
    if not binary.is_file() or binary.is_symlink() or not os.access(binary, os.X_OK):
        raise QualificationFailure("build", f"missing unique executable: {target}")
    rlibs = list((root / "target" / TARGET_TRIPLE / "release/deps").glob("libcss-*.rlib"))
    if len(rlibs) != 1:
        raise QualificationFailure("instrumentation", f"ambiguous CSS dependency artifact: {target}")
    return {"target": target, "binary": str(binary), "sha256": sha256(binary),
            "css_rlib": str(rlibs[0]), "css_rlib_sha256": sha256(rlibs[0]),
            "compiler_log": receipt["stdout"] + receipt["stderr"], "tools": tools}


def binary_witnesses(symbol_output, section_output):
    symbols = set(re.findall(r"(?m)^[0-9a-fA-F]+ [A-TV-Z] (\S+)$", symbol_output))
    sections = set(re.findall(r"\[\s*\d+\]\s+(\S+)\s+PROGBITS", section_output))
    return ({"__asan_init", "__sanitizer_cov_8bit_counters_init",
             "__sanitizer_cov_pcs_init"}.issubset(symbols) and
            {"__sancov_cntrs", "__sancov_pcs"}.issubset(sections))


def rust_flags(args):
    flags = []
    for index, token in enumerate(args):
        if token in ("-C", "-Z"):
            if index + 1 >= len(args):
                raise QualificationFailure("instrumentation", "truncated compiler flag")
            flags.append(token + args[index + 1])
        elif token.startswith(("-C", "-Z")) and token not in ("-C", "-Z"):
            flags.append(token)
    required = {"-Zsanitizer=address", "-Cpasses=sancov-module",
                "-Cllvm-args=-sanitizer-coverage-level=4",
                "-Cllvm-args=-sanitizer-coverage-inline-8bit-counters",
                "-Cllvm-args=-sanitizer-coverage-pc-table", "-Cdebug-assertions=yes"}
    if "-Cdebug-assertions" in flags:
        required.remove("-Cdebug-assertions=yes")
        required.add("-Cdebug-assertions")
    if not required.issubset(flags) or any(flags.count(flag) != 1 for flag in required):
        raise QualificationFailure("instrumentation", "complete CSS/target compiler flags missing")
    conflicting = ("-Zsanitizer=", "-Cpasses=", "-Cllvm-args=-sanitizer-coverage-level=",
                   "-Cllvm-args=-sanitizer-coverage-inline-8bit-counters",
                   "-Cllvm-args=-sanitizer-coverage-pc-table", "-Cdebug-assertions")
    for prefix in conflicting:
        if sum(flag.startswith(prefix) for flag in flags) != 1:
            raise QualificationFailure("instrumentation", f"conflicting compiler flag: {prefix}")
    return flags


def compiler_values(args, option):
    return [args[index + 1] for index, token in enumerate(args[:-1]) if token == option]


def compiler_invocations(log):
    found = []
    for line in log.splitlines():
        match = re.search(r"Running `([^`]+)`", line)
        if match:
            args = shlex.split(match.group(1))
            if "--crate-name" in args:
                found.append(args)
    return found


def compiler_source(args, cwd, expected):
    """Cargo's positional source is relative to the package/workspace rustc cwd."""
    crate_indices = [index for index, token in enumerate(args) if token == "--crate-name"]
    if len(crate_indices) != 1 or crate_indices[0] + 1 >= len(args):
        raise QualificationFailure("instrumentation", "ambiguous compiler crate/source argument")
    # Cargo inserts --edition between --crate-name and add_path_args. Require
    # exactly one positional Rust source rather than assuming its index.
    sources = [token for token in args[crate_indices[0] + 2:]
               if token.endswith(".rs") and not token.startswith("-")]
    if len(sources) != 1:
        raise QualificationFailure("instrumentation", "compiler source argument missing or ambiguous")
    source = sources[0]
    actual = (Path(cwd) / source).resolve()
    if actual != Path(expected).resolve():
        raise QualificationFailure("instrumentation", "crate source identity mismatch")
    return source


def prove_compiler_command(args, root, name, tools, deps, css_rlib=None):
    """Check the same parsed Cargo rustc command in build and terminal evidence."""
    cwd = root / "source/fuzz" if name != "css" else root / "source/crates/css"
    source = (cwd / "fuzz_targets" / (name + ".rs") if name != "css"
              else cwd / "src/lib.rs")
    if (not args or args[0] != tools.get("rustc") or
            compiler_values(args, "--crate-name") != [name] or
            compiler_values(args, "--out-dir") != [str(deps)]):
        raise QualificationFailure("instrumentation", "compiler/crate/output identity mismatch")
    source_arg = compiler_source(args, cwd, source)
    flags = rust_flags(args)
    suffix = [flag.split("=", 1)[1] for flag in flags if flag.startswith("-Cextra-filename=")]
    if len(suffix) != 1:
        raise QualificationFailure("instrumentation", "compiler output suffix missing")
    if name == "css":
        if not {"rlib", "lib"}.intersection(",".join(
                compiler_values(args, "--crate-type")).split(",")):
            raise QualificationFailure("instrumentation", "CSS crate type mismatch")
        output = deps / ("libcss" + suffix[0] + ".rlib")
    else:
        externs = compiler_values(args, "--extern")
        if (externs.count("css=" + str(css_rlib)) != 1 or
                sum(value.startswith("css=") for value in externs) != 1):
            raise QualificationFailure("instrumentation", "target CSS artifact linkage mismatch")
        output = deps / (name + suffix[0])
    return {"cwd": str(cwd), "source_arg": source_arg, "output": str(output)}


def check_binary(root, built, previous, evidence):
    """Associate compiler flags, reused CSS rlib and linked symbols with binary."""
    inv = compiler_invocations(built["compiler_log"])
    css = [args for args in inv if compiler_values(args, "--crate-name") == ["css"]]
    target = [args for args in inv if compiler_values(args, "--crate-name") == [built["target"]]]
    if len(target) != 1 or len(css) > 1 or (previous is None and len(css) != 1):
        raise QualificationFailure("instrumentation", "missing or ambiguous compiler invocation")
    deps = Path(built["binary"]).parent / "deps"
    target_context = prove_compiler_command(target[0], root, built["target"],
                                            built["tools"], deps, built["css_rlib"])
    if css:
        css_rustc = css[0]
    elif previous is not None:
        if (built["css_rlib"], built["css_rlib_sha256"]) != (previous["css_rlib"], previous["css_rlib_sha256"]):
            raise QualificationFailure("instrumentation", "verified CSS artifact not reused")
        css_rustc = previous["css_rustc"]
    else:
        raise QualificationFailure("instrumentation", "CSS compiler proof missing")
    css_context = prove_compiler_command(css_rustc, root, "css", built["tools"], deps)
    if css_context["output"] != built["css_rlib"]:
        raise QualificationFailure("instrumentation", "CSS compiler output differs from selected rlib")
    if sha256(Path(built["css_rlib"])) != built["css_rlib_sha256"]:
        raise QualificationFailure("instrumentation", "CSS artifact drift")
    compiled = Path(target_context["output"])
    if not compiled.is_file() or compiled.is_symlink() or sha256(compiled) != built["sha256"]:
        raise QualificationFailure("instrumentation", "compiler output differs from executed binary")
    witnesses = {"target_rustc": target[0], "css_rustc": css_rustc,
                 "target_source_context": target_context,
                 "css_source_context": css_context,
                 "compiler_sha256": built["tools"]["hashes"]["rustc"],
                 "css_rlib": built["css_rlib"], "css_rlib_sha256": built["css_rlib_sha256"],
                 "compiled_executable": str(compiled), "compiled_executable_sha256": sha256(compiled),
                 "css_rebuilt": bool(css)}
    for argv, key in (((built["tools"]["nm"], "-g", "--defined-only", built["binary"]), "symbols"),
                      ((built["tools"]["readelf"], "-W", "-S", built["binary"]), "sections")):
        receipt = run_command(list(argv), root, controlled_env(root, built["tools"]), 45, COMMAND_OUTPUT, root)
        evidence["commands"].append(receipt)
        require_command(receipt, "instrumentation")
        witnesses[key] = receipt["stdout"]
        receipt["stdout_sha256"] = hashlib.sha256(receipt["stdout"].encode()).hexdigest()
        receipt["stdout"] = "<retained in instrumentation witness>"
    if not binary_witnesses(witnesses["symbols"], witnesses["sections"]):
        raise QualificationFailure("instrumentation", "defined binary ASan/counter/PC witnesses missing")
    return witnesses


def run(root, built, target, seed, supervisor):
    """Execute the verified binary directly; disk monitor interrupts AJ5 safely."""
    if operation_remaining() <= PROCESS_SECONDS + 30:
        raise QualificationFailure("resource", "insufficient helper budget for supervised execution")
    artifact = root / "artifacts" / (target + "-failure")
    argv = [built["binary"], str(root / "corpus" / target)]
    if REGRESSION_INPUTS[target]:
        argv.append(str(root / "regressions" / target))
    argv += [f"-seed={seed}",
            "-runs=128", "-timeout=5", "-max_total_time=60", "-rss_limit_mb=2048",
            "-exact_artifact_path=" + str(artifact)]
    admission = verify_run_inputs(root, target)
    if argv[1:1 + len(admission["directories"])] != admission["directories"]:
        raise QualificationFailure("input", f"{target}: execution input directory order changed")
    stop = threading.Event()
    armed_lock = threading.Lock()
    armed = True
    low_disk = threading.Event()
    samples = []
    monitor_errors = []
    main_thread = threading.get_ident()
    initial_free = free_bytes(root)
    samples.append({"monotonic": time.monotonic(), "free_bytes": initial_free})
    if initial_free < OPERATIONAL_FREE:
        raise QualificationFailure("resource", f"{target}: disk below 5 GiB before execution")

    def monitor():
        nonlocal armed
        while not stop.wait(1):
            try:
                free = free_bytes(root)
            except OSError as error:
                monitor_errors.append(str(error))
                with armed_lock:
                    if armed:
                        signal.pthread_kill(main_thread, signal.SIGINT)
                return
            samples.append({"monotonic": time.monotonic(), "free_bytes": free})
            if free < OPERATIONAL_FREE:
                low_disk.set()
                with armed_lock:
                    if armed:
                        signal.pthread_kill(main_thread, signal.SIGINT)
                return

    monitor_thread = threading.Thread(target=monitor, name="css-fuzz-disk-monitor", daemon=True)
    cancellation_signals = (signal.SIGINT, signal.SIGTERM)
    previous_handlers = {signum: signal.getsignal(signum) for signum in cancellation_signals}
    # AJ5 temporarily installs its own handlers. Signals in the post-supervisor
    # window reach these handlers until cleanup has completed.
    outer_interruptions = []
    def outer_interrupted(signum, _frame):
        outer_interruptions.append(signum)
    saved_environment = dict(os.environ)
    saved_directory = Path.cwd()
    direct_directory = root / "tmp"
    real_dir(direct_directory)
    direct_environment = controlled_env(root, built["tools"])
    saved_core = resource.getrlimit(resource.RLIMIT_CORE)
    receipt = None
    restoration_errors = []
    try:
        for signum in cancellation_signals:
            signal.signal(signum, outer_interrupted)
        os.environ.clear()
        os.environ.update(direct_environment)
        resource.setrlimit(resource.RLIMIT_CORE, (0, saved_core[1]))
        os.chdir(direct_directory)
        monitor_thread.start()
        try:
            receipt = supervisor["supervise"](argv, inputs={}, process_seconds=PROCESS_SECONDS,
                                              case_seconds=PROCESS_SECONDS, output_limit=RUN_OUTPUT,
                                              measurement_records=False)
            # Record AJ5's uncertain group before any later interruption can
            # propagate. The owned directories and artifacts then remain in place.
            if not receipt.get("cleanup", {}).get("verified_absent"):
                _UNRESOLVED_GROUPS.append({"pgid": receipt.get("cleanup", {}).get("pgid"),
                                           "argv": argv, "cleanup": receipt.get("cleanup")})
        except BaseException as error:
            if not _UNRESOLVED_GROUPS:
                _UNRESOLVED_GROUPS.append({"pgid": None, "argv": argv,
                                           "cleanup": {"verified_absent": False,
                                                       "failure": "supervisor exception; ownership unknown"}})
            raise QualificationFailure("execution", f"{target}: supervisor raised {type(error).__name__}: {error}") from error
    finally:
        old_mask = signal.pthread_sigmask(signal.SIG_BLOCK, set(cancellation_signals))
        try:
            with armed_lock:
                armed = False
            stop.set()
            if monitor_thread.ident is not None:
                monitor_thread.join(timeout=2)
            for action in (lambda: os.chdir(saved_directory),
                           lambda: resource.setrlimit(resource.RLIMIT_CORE, saved_core)):
                try:
                    action()
                except BaseException as error:
                    restoration_errors.append(str(error))
            os.environ.clear()
            os.environ.update(saved_environment)
            for signum in set(cancellation_signals).intersection(signal.sigpending()):
                signal.sigwait({signum})
                outer_interruptions.append(signum)
        finally:
            for signum, handler in previous_handlers.items():
                signal.signal(signum, handler)
            signal.pthread_sigmask(signal.SIG_SETMASK, old_mask)
    if monitor_thread.is_alive():
        monitor_errors.append("disk monitor did not terminate")
    if receipt is None:
        raise QualificationFailure("execution", f"{target}: no supervisor receipt")
    if restoration_errors:
        receipt["failure"] = receipt.get("failure") or "environment restoration: " + "; ".join(restoration_errors)
    if outer_interruptions and not low_disk.is_set() and not monitor_errors:
        receipt["failure"] = receipt.get("failure") or (
            f"external interruption outside AJ5: signal {outer_interruptions[0]}")
    receipt["disk_samples"] = samples
    receipt["low_disk"] = low_disk.is_set()
    receipt["disk_monitor_failure"] = monitor_errors[0] if monitor_errors else None
    receipt["direct_environment"] = {key: direct_environment[key] for key in
        ("CARGO_HOME", "RUSTUP_HOME", "CARGO_TARGET_DIR", "CC", "CXX",
         "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER")}
    receipt["core_dump_soft_limit"] = 0
    receipt["working_directory"] = str(direct_directory)
    receipt["input_before_run"] = admission
    return receipt, artifact


def parse_runtime_output(output, target):
    if re.search(r"(?:ERROR|SUMMARY): .*?(?:Sanitizer|libFuzzer)|\bruntime error:|no instrumentation|Is the code instrumented for coverage\?", output, re.I):
        raise QualificationFailure("execution", f"{target}: sanitizer/instrumentation finding")
    counters = re.findall(r"Loaded\s+(\d+)\s+modules?\s*\((\d+)\s+inline 8-bit counters", output)
    pc_tables = re.findall(r"Loaded\s+(\d+)\s+PC tables?\s*\((\d+)\s+PCs", output)
    if len(counters) != 1 or len(pc_tables) != 1 or min(map(int, counters[0] + pc_tables[0])) <= 0:
        raise QualificationFailure("instrumentation", f"{target}: runtime coverage registration missing")
    done_markers = re.findall(r"(?m)^#(\d+)\s+DONE\b", output)
    run_totals = re.findall(r"\bDone\s+(\d+)\s+runs\b", output)
    progress = [int(value) for value in re.findall(r"(?m)^#(\d+)\s+", output)]
    if (done_markers != ["128"] or run_totals != ["128"] or
            any(value > 128 for value in progress) or progress != sorted(progress)):
        raise QualificationFailure("incomplete", f"{target}: exact 128 executions unproven")
    if not re.search(r"(?m)^#\d+\s+(?:NEW|REDUCE|pulse|INITED|DONE).*\bcov:\s*[1-9]\d*\s+ft:\s*[1-9]\d*", output):
        raise QualificationFailure("instrumentation", f"{target}: runtime coverage feedback missing")
    rss = [int(value) for value in re.findall(r"\brss:\s*(\d+)Mb\b", output)]
    if not rss or max(rss) > 2048:
        raise QualificationFailure("resource", f"{target}: RSS evidence missing or above 2048 MiB")
    return {"executions": 128, "registration": {"counters": list(counters[0]),
                                                "pc_tables": list(pc_tables[0])},
            "max_reported_rss_mib": max(rss), "runtime_feedback": True}


def validate_run(root, built, target, receipt, artifact):
    if str(receipt.get("failure", "")).startswith("external interruption outside AJ5"):
        raise QualificationFailure("interrupted", f"{target}: {receipt['failure']}")
    if receipt.get("low_disk"):
        raise QualificationFailure("resource", f"{target}: disk below 5 GiB")
    if receipt.get("disk_monitor_failure") or not valid_disk_samples(receipt.get("disk_samples")):
        raise QualificationFailure("resource", f"{target}: disk monitoring incomplete")
    if (receipt["exit"] != 0 or receipt["failure"] or
            not receipt["cleanup"]["leader_reaped"] or
            not receipt["cleanup"]["verified_absent"] or receipt["cleanup"].get("failure") or
            not isinstance(receipt.get("seconds"), (int, float)) or
            receipt["seconds"] > PROCESS_SECONDS + 10):
        raise QualificationFailure("execution", f"{target}: supervisor failure/cleanup uncertainty")
    if artifact.exists():
        raise QualificationFailure("execution", f"{target}: failure artifact")
    parsed = parse_runtime_output(receipt["stdout"] + receipt["stderr"], target)
    if sha256(Path(built["binary"])) != built["sha256"]:
        raise QualificationFailure("source", f"{target}: executable changed during execution")
    if sha256(Path(built["css_rlib"])) != built["css_rlib_sha256"]:
        raise QualificationFailure("source", f"{target}: CSS dependency artifact changed")
    before = receipt.get("input_before_run")
    after = verify_run_inputs(root, target, allow_generated=True)
    if (not isinstance(before, dict) or
            before != {**after, "generated_corpus": []}):
        raise QualificationFailure("input", f"{target}: pre-execution inventory or directory identity changed")
    for name, (size, digest) in INPUTS[target][1].items():
        original = root / "source/fuzz/corpus" / target / name
        copied = root / "corpus" / target / name
        if (not stat.S_ISREG(original.lstat().st_mode) or
                original.stat().st_size != size or sha256(original) != digest or
                not stat.S_ISREG(copied.lstat().st_mode) or
                copied.stat().st_size != size or sha256(copied) != digest):
            raise QualificationFailure("input", f"{target}/{name}: original or copied seed changed")
    regression_dir = root / "regressions" / target
    for name, (size, digest) in REGRESSION_INPUTS[target].items():
        original = root / "source/fuzz/regressions" / target / name
        copied = regression_dir / name
        if (not stat.S_ISREG(original.lstat().st_mode) or original.stat().st_size != size or
                sha256(original) != digest or not stat.S_ISREG(copied.lstat().st_mode) or
                copied.stat().st_size != size or sha256(copied) != digest):
            raise QualificationFailure("input", f"{target}/{name}: regression changed during execution")
    return {**parsed, "generated_corpus": after["generated_corpus"],
            "corpus_after_run": after["corpus"],
            "directory_identities_after_run": after["directory_identities"],
            "regressions_after_run": {name: {"bytes": size, "sha256": digest}
                                      for name, (size, digest) in REGRESSION_INPUTS[target].items()}}


def retain_failure(root, evidence):
    if _UNRESOLVED_GROUPS:
        evidence["unresolved_process_groups"] = list(_UNRESOLVED_GROUPS)
        artifacts = root / "artifacts"
        try:
            names = sorted(path.name for path in artifacts.iterdir())[:16] if artifacts.is_dir() else []
        except OSError:
            names = []
        evidence["unretained_failure_input"] = {
            "reason": "process-group absence uncertain; owned artifacts remain on runner",
            "names": names, "full_bytes_retained": False}
        raise QualificationFailure("cleanup", "failure artifacts preserved while process-group absence is uncertain")
    retained = list(evidence.get("failure_inputs", []))
    if not (root / "artifacts").exists():
        return
    for path in (root / "artifacts").iterdir():
        if path.is_symlink() or not path.is_file():
            evidence["unretained_failure_input"] = {"name": path.name,
                                                    "reason": "nonregular failure artifact",
                                                    "full_bytes_retained": False}
            raise QualificationFailure("evidence", "nonregular failure artifact")
        if path.stat().st_size > FAILURE_INPUT_LIMIT:
            evidence["oversize_failure_input"] = {"name": path.name, "bytes": path.stat().st_size,
                                                   "full_bytes_retained": False,
                                                   "reason": "unexpected input above pinned libFuzzer maximum"}
            raise QualificationFailure("resource-integrity", "failure input exceeds legitimate retention bound; full bytes unavailable")
        destination = root / "evidence" / path.name
        if destination.exists() or destination.is_symlink():
            raise QualificationFailure("evidence", "failure receipt destination occupied")
        if evidence_size(root) + path.stat().st_size > EVIDENCE_LIMIT - 1024 * 1024:
            evidence["unretained_failure_input"] = {"name": path.name, "bytes": path.stat().st_size,
                                                    "sha256": sha256(path),
                                                    "full_bytes_retained": False,
                                                    "reason": "evidence budget exhausted"}
            raise QualificationFailure("evidence", "failure input exceeds remaining evidence budget")
        path.replace(destination)
        retained.append({"name": destination.name, "bytes": destination.stat().st_size,
                         "sha256": sha256(destination)})
        evidence["failure_inputs"] = retained


def cleanup_owned(root, evidence, *, require_complete=True, preserve_artifacts=False):
    """Remove only marked, contained owned resources; leave evidence for upload."""
    real_dir(root)
    marker = root / ".css-instrumented-owned"
    if marker.read_text() != SCHEMA + "\n":
        raise QualificationFailure("cleanup", "ownership marker mismatch")
    if _UNRESOLVED_GROUPS:
        evidence["unresolved_process_groups"] = list(_UNRESOLVED_GROUPS)
        raise QualificationFailure("cleanup", "owned process-group absence uncertain; resources preserved")
    receipts = {row["path"]: row for row in evidence.get("cleanup", [])}
    for name in ("source", "cargo-home", "tools", "tool-build", "target",
                 "corpus", "regressions", "artifacts", "tmp"):
        path = root / name
        if not path.exists() and not path.is_symlink() and not require_complete:
            continue
        if name == "artifacts" and preserve_artifacts:
            receipts[name] = {"path": name, "verified_absent": False,
                              "preserved_due_to_unretained_failure_input": True}
            continue
        real_dir(path)
        if path.resolve().parent != root.resolve():
            raise QualificationFailure("cleanup", "owned directory escapes root")
        shutil.rmtree(path)
        receipts[name] = {"path": name, "verified_absent": not path.exists()}
    if not all(row["verified_absent"] or row.get("preserved_due_to_unretained_failure_input")
               for row in receipts.values()):
        raise QualificationFailure("cleanup", "owned resource remains")
    evidence["cleanup"] = list(receipts.values())
    return evidence["cleanup"]


def evidence_size(root):
    return sum(p.stat().st_size for p in (root / "evidence").rglob("*") if p.is_file())


def write_evidence(root, evidence):
    target = root / "evidence/qualification.json"
    temporary = root / "evidence/qualification.json.tmp"
    data = (json.dumps(evidence, sort_keys=True, indent=2) + "\n").encode()
    existing = evidence_size(root) - (target.stat().st_size if target.exists() else 0)
    reserve = 1024 * 1024 if evidence.get("failure_inputs") else FAILURE_INPUT_LIMIT + 1024 * 1024
    if existing + len(data) > EVIDENCE_LIMIT - reserve:
        raise QualificationFailure("evidence", "retained evidence exceeds reserved 64 MiB budget")
    try:
        with temporary.open("wb") as output:
            output.write(data)
        temporary.replace(target)
    finally:
        temporary.unlink(missing_ok=True)


def write_terminal_failure(root, evidence):
    """Publish a small terminal receipt if detailed failure evidence overflows."""
    def brief_failure(row):
        return {"category": str(row.get("category", "internal"))[:80],
                "detail": str(row.get("detail", ""))[:4096]}

    terminal = {"schema": SCHEMA, "state": evidence.get("state", "BLOCKED"),
                "identity": evidence.get("identity", {}),
                "primary_failure": brief_failure(evidence.get("primary_failure") or {}),
                "secondary_failures": [brief_failure(row) for row in
                                       evidence.get("secondary_failures", [])[:16]],
                "failure_inputs": evidence.get("failure_inputs", []),
                "unretained_failure_input": evidence.get("unretained_failure_input"),
                "oversize_failure_input": evidence.get("oversize_failure_input"),
                "retention_incomplete": bool(evidence.get("retention_incomplete")),
                "unresolved_process_groups": evidence.get("unresolved_process_groups", []),
                "cleanup": evidence.get("cleanup", []),
                "detailed_manifest_unavailable": True}
    data = json.dumps(terminal, sort_keys=True).encode()
    if len(data) > 256 * 1024:
        terminal["unresolved_process_groups"] = [{"pgid": row.get("pgid"),
                                                   "cleanup": {"verified_absent": False}}
                                                  for row in evidence.get("unresolved_process_groups", [])[:16]]
        data = json.dumps(terminal, sort_keys=True).encode()
    if len(data) > 256 * 1024:
        raise QualificationFailure("evidence", "terminal failure receipt exceeds 256 KiB")
    target = root / "evidence/qualification.json"
    temporary = root / "evidence/qualification.json.tmp"
    existing = evidence_size(root) - (target.stat().st_size if target.exists() else 0)
    if existing + len(data) > EVIDENCE_LIMIT - 1024 * 1024:
        raise QualificationFailure("evidence", "terminal failure receipt has no reserved capacity")
    try:
        temporary.write_bytes(data + b"\n")
        temporary.replace(target)
    finally:
        temporary.unlink(missing_ok=True)


def verify_tool_hashes(tools, expected):
    actual = {name: sha256(Path(tools[name])) for name in expected}
    if actual != expected:
        raise QualificationFailure("toolchain", "verified executable changed")
    return actual


def expected_command_argv(root, tools):
    """Exact ordered supervised setup, build, and binary-inspection commands."""
    dist = "https://static.rust-lang.org/dist/2025-12-08/channel-rust-nightly.toml"
    commands = [["curl", "--fail", "--location", "--max-time", "120", "--max-filesize",
                 "2097152", dist + suffix, "-o",
                 str(root / "tmp" / ("channel-rust-nightly.toml" + suffix))]
                for suffix in ("", ".sha256")]
    commands += [[tools["rustup"], "show", "home"],
                 [tools["rustup"], "toolchain", "install", NIGHTLY, "--profile", "minimal",
                  "--target", TARGET_TRIPLE, "--no-self-update"]]
    commands += [[tools["rustup"], "which", name, "--toolchain", NIGHTLY]
                 for name in ("rustc", "cargo")]
    commands += [[tools["rustc"], "--version", "--verbose"], [tools["cargo"], "-Vv"],
                 [tools["rustup"], "--version"],
                 [tools["rustup"], "component", "list", "--installed", "--toolchain", NIGHTLY],
                 [tools["rustup"], "target", "list", "--installed", "--toolchain", NIGHTLY]]
    commands += [[tools[name], "--version"] for name in ("clang", "clang++", "nm", "readelf")]
    commands += [[tools["clang++"], "-std=c++17", "-fsyntax-only", str(root / "tmp/cxx17.cc")],
                 [tools["cargo"], "install", "cargo-fuzz", "--version", "=0.13.1",
                  "--locked", "--root", str(root / "tools")],
                 [tools["cargo_fuzz"], "--version"],
                 [tools["cargo"], "fetch", "--manifest-path", str(root / "source/fuzz/Cargo.toml"),
                  "--target", TARGET_TRIPLE, "--locked"],
                 [tools["cargo"], "metadata", "--manifest-path",
                  str(root / "source/fuzz/Cargo.toml"), "--offline", "--locked",
                  "--filter-platform", TARGET_TRIPLE, "--format-version", "1"]]
    for target in INPUTS:
        binary = root / "target" / TARGET_TRIPLE / "release" / target
        commands += [[tools["cargo"], "fuzz", "build", target, "--fuzz-dir",
                      str(root / "source/fuzz"), "--target-dir", str(root / "target"),
                      "--target", TARGET_TRIPLE, "--sanitizer", "address",
                      "--debug-assertions", "--verbose"],
                     [tools["nm"], "-g", "--defined-only", str(binary)],
                     [tools["readelf"], "-W", "-S", str(binary)]]
    return commands


def is_sha256(value):
    return isinstance(value, str) and re.fullmatch(r"[0-9a-f]{64}", value) is not None


def valid_disk_samples(samples):
    return (isinstance(samples, list) and bool(samples) and
            all(isinstance(row, dict) and isinstance(row.get("free_bytes"), int) and
                row["free_bytes"] >= OPERATIONAL_FREE for row in samples))


def complete_cleanup(receipt):
    cleanup = receipt.get("cleanup", {}) if isinstance(receipt, dict) else {}
    return (cleanup.get("leader_reaped") is True and
            cleanup.get("verified_absent") is True and
            cleanup.get("failure") is None)


def validate_pass_evidence(evidence, environ, *, terminal=True, checkout=None):
    """One fail-closed shape/identity check shared by helper and output gate."""
    identity = evidence.get("identity", {})
    if evidence.get("schema") != SCHEMA or (terminal and evidence.get("state") != "PASS"):
        raise QualificationFailure("evidence", "terminal PASS evidence missing")
    for key, expected in (("repository", REPOSITORY), ("event", environ.get("GITHUB_EVENT_NAME")),
                          ("run_id", environ.get("GITHUB_RUN_ID")),
                          ("attempt", environ.get("GITHUB_RUN_ATTEMPT")),
                          ("sha", environ.get("GITHUB_SHA")),
                          ("workflow_ref", environ.get("GITHUB_WORKFLOW_REF")),
                          ("workflow_sha", environ.get("GITHUB_WORKFLOW_SHA")),
                          ("pr_head", environ.get("PR_HEAD_SHA", "")),
                          ("pr_base", environ.get("PR_BASE_SHA", ""))):
        if not expected or identity.get(key) != expected:
            # Empty PR fields are valid only on a push.
            if key not in ("pr_head", "pr_base") or identity.get(key) != "" or expected != "":
                raise QualificationFailure("evidence", f"source/workflow/run identity mismatch: {key}")
    if (not re.fullmatch(r"[0-9a-f]{40}", identity.get("tree", "")) or
            not re.fullmatch(r"[0-9a-f]{64}", identity.get("workflow_sha256", "")) or
            not re.fullmatch(r"[0-9a-f]{40}", identity.get("workflow_blob", ""))):
        raise QualificationFailure("evidence", "incomplete workflow/source identity")
    if identity.get("locks") != LOCK_SHA256 or identity.get("inputs") != {
            name: {filename: digest for filename, (_size, digest) in rows.items()}
            for name, (_seed, rows) in INPUTS.items()} or identity.get("regression_inputs") != {
            name: {filename: digest for filename, (_size, digest) in rows.items()}
            for name, rows in REGRESSION_INPUTS.items()}:
        raise QualificationFailure("evidence", "approved source lock/input identities missing")
    if evidence.get("source_final") != {key: identity.get(key) for key in
                                         ("sha", "tree", "workflow_sha256", "locks", "inputs", "regression_inputs")}:
        raise QualificationFailure("evidence", "final source verification missing")
    if evidence.get("export_final_verified") is not True:
        raise QualificationFailure("evidence", "final exported source verification missing")
    exported = evidence.get("export", {})
    manifest = exported.get("manifest", [])
    archive = exported.get("archive_command", {})
    if (not re.fullmatch(r"[0-9a-f]{64}", exported.get("archive_sha256", "")) or
            not isinstance(exported.get("archive_bytes"), int) or exported["archive_bytes"] <= 0 or
            not manifest or len({row.get("path") for row in manifest}) != len(manifest) or
            any(row.get("mode") not in ("100644", "100755", "120000") or
                not re.fullmatch(r"[0-9a-f]{40}", row.get("git_blob", "")) or
                not re.fullmatch(r"[0-9a-f]{64}", row.get("sha256", "")) or
                not isinstance(row.get("bytes"), int) for row in manifest) or
            archive.get("exit") != 0 or archive.get("failure") is not None or
            not complete_cleanup(archive) or
            not valid_disk_samples(archive.get("disk_samples"))):
        raise QualificationFailure("evidence", "export/archive evidence incomplete")
    if checkout is not None and manifest != git_expected_manifest(checkout):
        raise QualificationFailure("evidence", "export inventory differs from integration Git tree")
    runner = identity.get("runner", {})
    host = identity.get("host", {})
    if (runner.get("RUNNER_OS") != "Linux" or runner.get("RUNNER_ARCH") != "X64" or
            not runner.get("ImageOS", "").startswith("ubuntu24") or
            not runner.get("ImageVersion") or
            host.get("sysname") != "Linux" or host.get("machine") != "x86_64" or
            not host.get("release")):
        raise QualificationFailure("evidence", "runner image/host evidence missing")
    tools = evidence.get("tools", {})
    tool_names = {"rustc", "cargo", "rustup", "clang", "clang++", "nm", "readelf", "cargo_fuzz"}
    tool_hashes = tools.get("hashes", {})
    dependencies = evidence.get("dependencies", {})
    if (not isinstance(tool_hashes, dict) or set(tool_hashes) != tool_names or
            any(not is_sha256(value) for value in tool_hashes.values()) or
            any(not isinstance(tools.get(name), str) or not Path(tools[name]).is_absolute()
                for name in tool_names) or
            not Path(tools.get("rustup_home", "")).is_absolute() or
            not Path(tools.get("host_cargo_home", "")).is_absolute() or
            Path(tools.get("rustup", "/")).name != "rustup" or
            Path(tools.get("rustup", "/")).parent.parent !=
                Path(tools.get("host_cargo_home", "")) or
            evidence.get("tools_final") != tool_hashes or
            not is_sha256(dependencies.get("cargo_fuzz_sha256")) or
            dependencies.get("cargo_fuzz_sha256") != tool_hashes["cargo_fuzz"] or
            dependencies.get("locks") != LOCK_SHA256 or
            not is_sha256(dependencies.get("registry_package_sha256")) or
            not is_sha256(dependencies.get("packaged_lock_sha256")) or
            not isinstance(dependencies.get("resolved_nodes"), int) or
            dependencies["resolved_nodes"] <= 0 or
            not isinstance(dependencies.get("resolved_packages"), int) or
            dependencies["resolved_packages"] <= 0 or
            any(not tools.get("versions", {}).get(name) for name in
                ("rustc", "cargo", "rustup", "components", "target", "clang", "clang++", "nm", "readelf")) or
            "1.94.0-nightly (ba2142a19 2025-12-07)" not in tools["versions"]["rustc"] or
            "host: " + TARGET_TRIPLE not in tools["versions"]["rustc"] or
            "LLVM version:" not in tools["versions"]["rustc"] or
            any(name + "-" + TARGET_TRIPLE not in
                tools["versions"]["components"].splitlines() for name in COMPONENT_XZ) or
            TARGET_TRIPLE not in tools["versions"]["target"].splitlines() or
            not isinstance(evidence.get("initial_free_bytes"), int) or
            evidence["initial_free_bytes"] < INITIAL_FREE):
        raise QualificationFailure("evidence", "tool/dependency proof incomplete")
    commands = evidence.get("commands", [])
    if (not commands or any(not row.get("argv") or row.get("exit") != 0 or
                            row.get("failure") is not None or not complete_cleanup(row) or
                            not valid_disk_samples(row.get("disk_samples"))
                            for row in commands)):
        raise QualificationFailure("evidence", "bounded tool/build/inspection command receipts missing")
    inputs = evidence.get("inputs", {})
    targets = evidence.get("targets", {})
    if set(targets) != set(INPUTS) or set(inputs) != set(INPUTS):
        raise QualificationFailure("evidence", "three-target inventory incomplete")
    operation = Path(targets["css_tokenizer"].get("build", {}).get("binary", "/"))
    if len(operation.parents) < 4 or [row["argv"] for row in commands] != expected_command_argv(
            operation.parents[3], tools):
        raise QualificationFailure("evidence", "exact ordered qualification commands missing")
    if (commands[2].get("stdout", "").strip() != tools["rustup_home"] or
            "0.13.1" not in next(row for row in commands if row["argv"] ==
                                  [tools["cargo_fuzz"], "--version"]).get("stdout", "")):
        raise QualificationFailure("evidence", "host Rustup/cargo-fuzz command identity mismatch")
    operation_root = operation.parents[3]
    bootstrap = {"CARGO_HOME": tools["host_cargo_home"], "RUSTUP_HOME": None,
                 "RUSTUP_TOOLCHAIN": None, "RUSTC": None,
                 "PATH_PREFIX": str(Path(tools["rustup"]).parent)}
    for index in range(2, 16):
        expected = {**bootstrap, "RUSTUP_HOME": tools["rustup_home"] if index > 2 else None}
        if commands[index].get("selected_environment") != expected:
            raise QualificationFailure("evidence", "hosted Rustup bootstrap environment missing")
    private = controlled_env(operation_root, tools)
    private["CARGO_TARGET_DIR"] = str(operation_root / "tool-build")
    for index in range(16, 20):
        private["CARGO_NET_OFFLINE"] = "true" if index == 19 else "false"
        if commands[index].get("selected_environment") != private_environment_identity(private):
            raise QualificationFailure("evidence", "private Cargo preparation environment missing")
    if dependencies.get("environment") != {
            "CARGO_HOME": str(operation_root / "cargo-home"),
            "CARGO_TARGET_DIR": str(operation_root / "tool-build"),
            "RUSTUP_TOOLCHAIN": NIGHTLY, "CARGO_NET_OFFLINE": "true"}:
        raise QualificationFailure("evidence", "locked Linux dependency preparation identity missing")
    previous_css = None
    shared_input_directories = None
    for name, (seed, expected_inputs) in INPUTS.items():
        row = targets[name]
        expected_corpus = {filename: {"bytes": size, "sha256": digest}
                           for filename, (size, digest) in expected_inputs.items()}
        expected_regressions = {filename: {"bytes": size, "sha256": digest}
                                for filename, (size, digest) in REGRESSION_INPUTS[name].items()}
        if (row.get("seed") != seed or inputs[name].get("count") != len(expected_inputs) or
                inputs[name].get("regression_count") != len(expected_regressions) or
                inputs[name].get("effective_count") != len(expected_inputs) + len(expected_regressions) or
                inputs[name].get("regressions") != expected_regressions or
                inputs[name].get("excluded") != ["README.md"] or
                set(inputs[name].get("entries", {})) != set(expected_inputs)):
            raise QualificationFailure("evidence", f"{name}: seed or input identity missing")
        for filename, (size, digest) in expected_inputs.items():
            if inputs[name]["entries"].get(filename) != {"bytes": size, "sha256": digest}:
                raise QualificationFailure("evidence", f"{name}: input identity mismatch")
        built, witness, receipt, accepted = (row.get(key, {}) for key in
                                             ("build", "instrumentation", "run", "acceptance"))
        cleanup = receipt.get("cleanup", {})
        direct = receipt.get("direct_environment", {})
        binary = Path(built.get("binary", "/"))
        if not binary.is_absolute() or len(binary.parents) < 4:
            raise QualificationFailure("evidence", f"{name}: executable path missing")
        root = binary.parents[3]
        admission = receipt.get("input_before_run", {})
        expected_directories = [str(root / "corpus" / name)]
        if expected_regressions:
            expected_directories.append(str(root / "regressions" / name))
        directory_identities = admission.get("directory_identities", {}) if isinstance(admission, dict) else {}
        if (not isinstance(admission, dict) or
                admission.get("directories") != expected_directories or
                admission.get("corpus") != expected_corpus or
                admission.get("regressions") != expected_regressions or
                admission.get("effective_count") != len(expected_corpus) + len(expected_regressions) or
                admission.get("generated_corpus") != [] or
                not isinstance(directory_identities, dict) or
                set(directory_identities) != {"root", "corpus_root", "regressions_root",
                                              "corpus", "regressions"} or
                any(not isinstance(identity, dict) or
                    set(identity) != {"device", "inode"} or
                    not all(type(value) is int and value > 0 for value in identity.values())
                    for identity in directory_identities.values())):
            raise QualificationFailure("evidence", f"{name}: pre-execution input admission missing")
        shared_now = {key: directory_identities[key] for key in
                      ("root", "corpus_root", "regressions_root")}
        if shared_input_directories is None:
            shared_input_directories = shared_now
        elif shared_now != shared_input_directories:
            raise QualificationFailure("evidence", f"{name}: owned input parent changed between targets")
        expected_argv = [str(binary), str(root / "corpus" / name)]
        if expected_regressions:
            expected_argv.append(str(root / "regressions" / name))
        expected_argv += [f"-seed={seed}",
                         "-runs=128", "-timeout=5", "-max_total_time=60", "-rss_limit_mb=2048",
                         "-exact_artifact_path=" + str(root / "artifacts" / (name + "-failure"))]
        build_argv = [tools["cargo"], "fuzz", "build", name, "--fuzz-dir",
                      str(root / "source/fuzz"), "--target-dir", str(root / "target"),
                      "--target", TARGET_TRIPLE, "--sanitizer", "address",
                      "--debug-assertions", "--verbose"]
        build_receipts = [command for command in commands if command["argv"] == build_argv]
        if len(build_receipts) != 1:
            raise QualificationFailure("evidence", f"{name}: build receipt missing")
        build_receipt = build_receipts[0]
        compiler_log = built.get("compiler_log")
        if (not isinstance(compiler_log, str) or not compiler_log or
                len(compiler_log.encode()) > 2 * COMMAND_OUTPUT or
                build_receipt.get("compiler_log_sha256") !=
                hashlib.sha256(compiler_log.encode()).hexdigest()):
            raise QualificationFailure("evidence", f"{name}: raw compiler evidence incomplete")
        selected = build_receipt.get("selected_environment", {})
        private["CARGO_TARGET_DIR"] = str(root / "target")
        private["CARGO_NET_OFFLINE"] = "true"
        if selected != private_environment_identity(private):
            raise QualificationFailure("evidence", f"{name}: build environment identity missing")
        invocations = compiler_invocations(compiler_log)
        target_commands = [args for args in invocations if
                           compiler_values(args, "--crate-name") == [name]]
        css_commands = [args for args in invocations if
                        compiler_values(args, "--crate-name") == ["css"]]
        if (len(target_commands) != 1 or len(css_commands) > 1 or
                (previous_css is None and len(css_commands) != 1) or
                witness.get("target_rustc") != target_commands[0] or
                witness.get("css_rebuilt") is not bool(css_commands)):
            raise QualificationFailure("evidence", f"{name}: compiler invocation witness mismatch")
        deps = root / "target" / TARGET_TRIPLE / "release/deps"
        target_context = prove_compiler_command(target_commands[0], root, name,
                                                tools, deps, built.get("css_rlib"))
        if (witness.get("target_source_context") != target_context or
                witness.get("compiled_executable") != target_context["output"]):
            raise QualificationFailure("evidence", f"{name}: target source/output proof incomplete")
        if css_commands:
            css_command = css_commands[0]
            css_context = prove_compiler_command(css_command, root, "css", tools, deps)
        else:
            if (previous_css is None or
                    (built.get("css_rlib"), built.get("css_rlib_sha256")) !=
                    (previous_css["rlib"], previous_css["sha256"])):
                raise QualificationFailure("evidence", f"{name}: CSS artifact reuse unproven")
            css_command, css_context = previous_css["command"], previous_css["context"]
        if (witness.get("css_rustc") != css_command or
                witness.get("css_source_context") != css_context or
                css_context["output"] != built.get("css_rlib")):
            raise QualificationFailure("evidence", f"{name}: CSS source/artifact proof incomplete")
        for inspection_argv, key in (([tools["nm"], "-g", "--defined-only", str(binary)], "symbols"),
                                     ([tools["readelf"], "-W", "-S", str(binary)], "sections")):
            matches = [command for command in commands if command["argv"] == inspection_argv]
            raw = witness.get(key)
            if (len(matches) != 1 or not isinstance(raw, str) or
                    len(raw.encode()) > COMMAND_OUTPUT or
                    matches[0].get("stdout_sha256") != hashlib.sha256(raw.encode()).hexdigest() or
                    matches[0].get("stdout") != "<retained in instrumentation witness>"):
                raise QualificationFailure("evidence", f"{name}: binary inspection receipt mismatch")
        previous_css = {"rlib": built.get("css_rlib"), "sha256": built.get("css_rlib_sha256"),
                        "command": css_command, "context": css_context}
        if (binary != root / "target" / TARGET_TRIPLE / "release" / name or
                built.get("css_rlib") != witness.get("css_rlib") or
                receipt.get("argv") != expected_argv or
                not isinstance(receipt.get("stdout"), str) or
                not isinstance(receipt.get("stderr"), str) or
                not isinstance(witness.get("target_rustc"), list) or
                not isinstance(witness.get("css_rustc"), list)):
            raise QualificationFailure("evidence", f"{name}: exact execution/compiler binding missing")
        parsed = parse_runtime_output(receipt["stdout"] + receipt["stderr"], name)
        if any(accepted.get(key) != value for key, value in parsed.items()):
            raise QualificationFailure("evidence", f"{name}: runtime acceptance contradicts raw output")
        generated = accepted.get("generated_corpus")
        if (not isinstance(generated, list) or
                len({row.get("name") for row in generated if isinstance(row, dict)}) != len(generated) or
                any(not isinstance(row, dict) or
                    not isinstance(row.get("name"), str) or not row["name"] or
                    row["name"] in (".", "..") or "/" in row["name"] or
                    row["name"] in expected_inputs or
                    not isinstance(row.get("bytes"), int) or not 0 <= row["bytes"] <= 4096 or
                    not is_sha256(row.get("sha256")) for row in generated)):
            raise QualificationFailure("evidence", f"{name}: generated corpus inventory incomplete")
        if (built.get("target") != name or
                not is_sha256(built.get("sha256")) or
                not is_sha256(built.get("css_rlib_sha256")) or
                witness.get("compiled_executable_sha256") != built.get("sha256") or
                witness.get("css_rlib_sha256") != built.get("css_rlib_sha256") or
                witness.get("compiler_sha256") != tools["hashes"].get("rustc") or
                not witness.get("target_rustc") or not witness.get("css_rustc") or
                not binary_witnesses(witness.get("symbols", ""), witness.get("sections", "")) or
                receipt.get("exit") != 0 or receipt.get("failure") is not None or
                receipt.get("core_dump_soft_limit") != 0 or
                direct.get("CXX") != tools.get("clang++") or
                direct.get("CC") != tools.get("clang") or
                direct.get("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER") != tools.get("clang") or
                direct.get("CARGO_HOME") != str(root / "cargo-home") or
                direct.get("RUSTUP_HOME") != tools["rustup_home"] or
                direct.get("CARGO_TARGET_DIR") != str(root / "target") or
                receipt.get("working_directory") != str(root / "tmp") or
                not isinstance(receipt.get("seconds"), (int, float)) or
                receipt.get("seconds", 0) > PROCESS_SECONDS + 10 or
                not complete_cleanup(receipt) or receipt.get("low_disk") or
                receipt.get("disk_monitor_failure") or
                not valid_disk_samples(receipt.get("disk_samples")) or
                accepted.get("corpus_after_run") != expected_corpus or
                accepted.get("directory_identities_after_run") != directory_identities or
                accepted.get("regressions_after_run") != expected_regressions or
                accepted.get("executions") != 128 or accepted.get("runtime_feedback") is not True or
                not isinstance(accepted.get("max_reported_rss_mib"), int) or
                not 0 < accepted["max_reported_rss_mib"] <= 2048 or
                not accepted.get("registration", {}).get("counters") or
                not accepted.get("registration", {}).get("pc_tables")):
            raise QualificationFailure("evidence", f"{name}: incomplete instrumentation/execution/cleanup")
    expected_cleanup = {"source", "cargo-home", "tools", "tool-build",
                        "target", "corpus", "regressions", "artifacts", "tmp"}
    if ({row.get("path") for row in evidence.get("cleanup", [])} != expected_cleanup or
            any(row.get("verified_absent") is not True for row in evidence["cleanup"]) or
            evidence.get("failure_inputs") or evidence.get("primary_failure") or
            evidence.get("secondary_failures") or evidence.get("unresolved_process_groups") or
            evidence.get("retention_incomplete") or evidence.get("unretained_failure_input") or
            evidence.get("oversize_failure_input")):
        raise QualificationFailure("evidence", "owned cleanup or failure state incomplete")
    return identity["sha"], identity["tree"]


def main(argv=None, environ=None):
    global _OPERATION_STARTED
    parser = argparse.ArgumentParser()
    parser.add_argument("--checkout", type=Path, required=True)
    parser.add_argument("--operation-root", type=Path, required=True)
    args = parser.parse_args(argv)
    env = dict(os.environ if environ is None else environ)
    root = args.operation_root
    runner_temp = Path(env.get("RUNNER_TEMP", ""))
    if not runner_temp.is_absolute() or not runner_temp.exists():
        raise SystemExit("verified RUNNER_TEMP required")
    real_dir(runner_temp)
    if (root.exists() or root.is_symlink() or not root.is_absolute() or
            root.parent != runner_temp or root.parent.resolve() != runner_temp.resolve()):
        raise SystemExit("operation root must be a new direct child of real RUNNER_TEMP")
    root.mkdir(mode=0o700)
    (root / ".css-instrumented-owned").write_text(SCHEMA + "\n")
    (root / "evidence").mkdir()
    evidence = {"schema": SCHEMA, "state": "RUNNING", "commands": [], "targets": {},
                "failure_inputs": [], "primary_failure": None, "secondary_failures": []}
    _UNRESOLVED_GROUPS.clear()
    _OPERATION_STARTED = time.monotonic()
    write_evidence(root, evidence)
    global _SUPERVISOR
    try:
        identity = preflight(args.checkout, env)
        evidence["identity"] = identity
        supervisor_source = args.checkout / "tools/perf/aj5_diagnostics_probe.py"
        supervisor_blob = subprocess.check_output(
            ["git", "-C", str(args.checkout), "show",
             "HEAD:tools/perf/aj5_diagnostics_probe.py"], timeout=60)
        if supervisor_source.read_bytes() != supervisor_blob:
            raise QualificationFailure("source", "AJ5 supervisor differs from committed source")
        evidence["supervisor_sha256"] = sha256(supervisor_source)
        _SUPERVISOR = _load_supervisor(supervisor_source)
        if free_bytes(root) < INITIAL_FREE:
            raise QualificationFailure("resource", "initial free space below 8 GiB")
        evidence["initial_free_bytes"] = free_bytes(root)
        evidence["export"] = prepare(args.checkout, root)
        verify_export(root / "source", evidence["export"]["manifest"])
        write_evidence(root, evidence)
        setup_started = time.monotonic()
        tools = verify_tools(root, evidence, setup_started)
        evidence["tools"] = tools
        package = install_cargo_fuzz(root, tools, evidence, setup_started)
        evidence["dependencies"] = {**package, **fetch_locked(root, tools, evidence)}
        tools["hashes"]["cargo_fuzz"] = evidence["dependencies"]["cargo_fuzz_sha256"]
        evidence["inputs"] = copy_inputs(root)
        write_evidence(root, evidence)
        previous = None
        for target, (seed, _) in INPUTS.items():
            built = build(root, tools, target, evidence)
            witness = check_binary(root, built, previous, evidence)
            verify_tool_hashes(tools, tools["hashes"])
            receipt, artifact = run(root, built, target, seed, _SUPERVISOR)
            evidence["targets"][target] = {"seed": seed,
                                           "build": {key: value for key, value in built.items()
                                                     if key != "tools"},
                                           "instrumentation": witness, "run": receipt}
            result = validate_run(root, built, target, receipt, artifact)
            evidence["targets"][target]["acceptance"] = result
            previous = {**built, "css_rustc": witness["css_rustc"]}
            write_evidence(root, evidence)
        final_source = source_snapshot(args.checkout)
        if final_source != {key: identity[key] for key in
                            ("sha", "tree", "workflow_sha256", "locks", "inputs", "regression_inputs")}:
            raise QualificationFailure("source", "final checkout source changed")
        verify_export(root / "source", evidence["export"]["manifest"])
        evidence["export_final_verified"] = True
        for name, digest in LOCK_SHA256.items():
            if sha256(root / "source" / name) != digest:
                raise QualificationFailure("dependency", "exported lockfile changed")
        retain_failure(root, evidence)
        if evidence["failure_inputs"]:
            raise QualificationFailure("execution", "failure artifact materialized")
        evidence["tools_final"] = verify_tool_hashes(tools, tools["hashes"])
        cleanup_owned(root, evidence)
        final_source = source_snapshot(args.checkout)
        if final_source != {key: identity[key] for key in
                            ("sha", "tree", "workflow_sha256", "locks", "inputs", "regression_inputs")}:
            raise QualificationFailure("source", "final checkout source changed after cleanup")
        evidence["source_final"] = final_source
        validate_pass_evidence(evidence, env, terminal=False, checkout=args.checkout)
        evidence["state"] = "PASS"
        write_evidence(root, evidence)
        _OPERATION_STARTED = None
        return 0
    except BaseException as error:
        evidence["primary_failure"] = {"category": getattr(error, "category", "internal"), "detail": str(error)}
        evidence["state"] = ("INCOMPLETE" if getattr(error, "category", None) == "incomplete"
                             else "FAIL" if evidence["targets"] else "BLOCKED")
        try:
            retain_failure(root, evidence)
        except (QualificationFailure, OSError) as secondary:
            evidence["secondary_failures"].append({"category": getattr(secondary, "category", "evidence"),
                                                   "detail": str(secondary)})
            evidence["retention_incomplete"] = True
        try:
            cleanup_owned(root, evidence, require_complete=False,
                          preserve_artifacts=bool(evidence.get("retention_incomplete")))
        except (QualificationFailure, OSError) as secondary:
            evidence["secondary_failures"].append({"category": "cleanup", "detail": str(secondary)})
        try:
            write_evidence(root, evidence)
        except (QualificationFailure, OSError) as secondary:
            evidence["secondary_failures"].append({"category": "evidence", "detail": str(secondary)})
            try:
                write_terminal_failure(root, evidence)
            except (QualificationFailure, OSError) as terminal_error:
                print(f"terminal evidence write failed: {terminal_error}", file=sys.stderr)
        print(f"{evidence['primary_failure']['category']}: {error}", file=sys.stderr)
        _OPERATION_STARTED = None
        return 1


if __name__ == "__main__":
    sys.exit(main())
