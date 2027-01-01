mod support;

use std::process::Command;

#[test]
fn independent_processes_produce_identical_output_and_exit() {
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
            .output()
            .unwrap()
    };
    let first = run();
    support::assert_local_summary_exit(&first);
    for _ in 0..3 {
        let next = run();
        assert_eq!(next.status.code(), first.status.code());
        assert_eq!(next.stdout, first.stdout);
        assert_eq!(next.stderr, first.stderr);
    }
}

#[test]
fn exact_selection_and_invalid_identity_have_explicit_exits() {
    let selected = Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
        .arg("canvas/cascade")
        .output()
        .unwrap();
    assert!(selected.status.success());
    assert!(String::from_utf8_lossy(&selected.stdout).starts_with("PASS canvas/cascade\n"));
    assert!(!String::from_utf8_lossy(&selected.stdout).contains("canvas/root"));
    let invalid = Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
        .arg("unknown")
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(2));
    assert_eq!(
        invalid.stdout,
        b"ERROR command: unknown test identity \"unknown\"\n"
    );
}

#[test]
fn al5_margin_collapse_matches_the_expected_browser_layout() {
    let output = Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
        .arg("layout/margin-collapse")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(output.stdout.starts_with(b"PASS layout/margin-collapse\n"));
}

#[test]
fn ag8_suites_are_deterministic_in_independent_processes_without_backends() {
    let elsewhere = tempfile::tempdir().unwrap();
    for (suite, exit, summary) in [
        (
            "addressing",
            0,
            "SUMMARY PASS=22 FAIL=0 XFAIL=0 XPASS=0 UNSUPPORTED=2 SKIP=0 ERROR=0 INCOMPLETE=0",
        ),
        (
            "ci",
            0,
            "SUMMARY PASS=7 FAIL=0 XFAIL=0 XPASS=0 UNSUPPORTED=0 SKIP=0 ERROR=0 INCOMPLETE=0",
        ),
        (
            "interaction",
            0,
            "SUMMARY PASS=2 FAIL=0 XFAIL=0 XPASS=0 UNSUPPORTED=0 SKIP=0 ERROR=0 INCOMPLETE=0",
        ),
        (
            "extended",
            3,
            "SUMMARY PASS=7 FAIL=0 XFAIL=0 XPASS=0 UNSUPPORTED=2 SKIP=0 ERROR=0 INCOMPLETE=2",
        ),
    ] {
        let run = |cwd: &std::path::Path| {
            Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
                .args(["--suite", suite])
                .current_dir(cwd)
                .env("BORROWSER_CHROMIUM_EXECUTABLE", "/must/not/be/accessed")
                .env("AWS_CONFIG_FILE", "/must/not/be/accessed")
                .env("AWS_SHARED_CREDENTIALS_FILE", "/must/not/be/accessed")
                .output()
                .unwrap()
        };
        let first = run(std::path::Path::new(env!("CARGO_MANIFEST_DIR")));
        assert_eq!(first.status.code(), Some(exit));
        support::assert_local_summary_exit(&first);
        let text = std::str::from_utf8(&first.stdout).unwrap();
        assert_eq!(text.lines().last(), Some(summary));
        assert!(text.contains(&format!(
            "INDEPENDENT_EXPECTATIONS XFAIL={}\n",
            if suite == "extended" { 2 } else { 0 }
        )));
        for _ in 0..2 {
            let next = run(elsewhere.path());
            assert_eq!(next.status.code(), first.status.code());
            assert_eq!(next.stdout, first.stdout);
            assert_eq!(next.stderr, first.stderr);
        }
    }
}

#[test]
fn ag8_selection_errors_are_invocation_failures_without_case_results() {
    for args in [
        vec!["--suite"],
        vec!["--suite", "unknown"],
        vec!["--suite", "ci", "--suite", "ci"],
        vec!["--suite", "ci", "wpt/rgb-alias-p6"],
        vec!["--suite", "ci", "unknown"],
        vec!["--suite", "ci", "canvas/root", "canvas/cascade"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.starts_with("ERROR "));
        assert!(!stdout.contains("SUMMARY"));
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("RUN_ERROR scope=invocation errors=1 origin=harness"));
        assert!(stderr.contains("case_results=not_published"));
        assert!(stderr.contains("REPRO command:"));
    }
    let output = Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
        .args(["--suite", "ci", "canvas/root"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8(output.stdout).unwrap().ends_with(
        "SUMMARY PASS=1 FAIL=0 XFAIL=0 XPASS=0 UNSUPPORTED=0 SKIP=0 ERROR=0 INCOMPLETE=0\n"
    ));
}

#[test]
fn ai9_networking_suite_is_required_stable_and_source_independent() {
    let elsewhere = tempfile::tempdir().unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
            .args(["--suite", "networking"])
            .current_dir(elsewhere.path())
            .env("BORROWSER_CHROMIUM_EXECUTABLE", "/must/not/launch")
            .env("AWS_CONFIG_FILE", "/must/not/read")
            .env("AWS_SHARED_CREDENTIALS_FILE", "/must/not/read")
            .output()
            .unwrap()
    };
    let first = run();
    assert_eq!(first.status.code(), Some(0));
    support::assert_local_summary_exit(&first);
    let stdout = std::str::from_utf8(&first.stdout).unwrap();
    assert_eq!(
        stdout
            .lines()
            .filter(|l| l.starts_with("PASS networking/fetch/"))
            .count(),
        16
    );
    assert_eq!(
        stdout
            .lines()
            .filter(|l| l.starts_with("UNSUPPORTED networking/fetch/"))
            .count(),
        2
    );
    assert!(stdout.contains("GROUP networking/fetch PASS=16 FAIL=0 XFAIL=0 XPASS=0 UNSUPPORTED=2 SKIP=0 ERROR=0 INCOMPLETE=0"));
    let next = run();
    assert_eq!(first.stdout, next.stdout);
    assert_eq!(first.stderr, next.stderr);
}

#[test]
fn aj10_suite_inventory_and_fresh_process_snapshots() {
    let elsewhere = tempfile::tempdir().unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
            .current_dir(elsewhere.path())
            .env_remove("BORROWSER_CHROMIUM_EXECUTABLE")
            .args(["--suite", "assembly"])
            .output()
            .unwrap()
    };
    let first = run();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stdout)
    );
    support::assert_local_summary_exit(&first);
    let output = std::str::from_utf8(&first.stdout).unwrap();
    assert_eq!(
        output
            .lines()
            .filter(|s| s.starts_with("PASS assembly/"))
            .count(),
        14
    );
    let scenarios: usize = output
        .lines()
        .filter_map(|s| s.strip_prefix("  assembly: "))
        .map(|s| {
            serde_json::from_str::<serde_json::Value>(s).unwrap()["scenarios"]
                .as_array()
                .unwrap()
                .len()
        })
        .sum();
    assert_eq!(scenarios, 16);
    let next = run();
    assert_eq!(
        (next.status, next.stdout, next.stderr),
        (first.status, first.stdout, first.stderr)
    );
    let catalogue = Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
        .current_dir(elsewhere.path())
        .output()
        .unwrap();
    assert_eq!(catalogue.status.code(), Some(3));
    support::assert_local_summary_exit(&catalogue);
    let output = std::str::from_utf8(&catalogue.stdout).unwrap();
    assert!(
        output
            .lines()
            .any(|line| line == "PASS layout/normal-inline-flow")
    );
    assert!(
        output
            .lines()
            .any(|line| line == "PASS layout/static-positioning")
    );
    for id in [
        "layout/advanced-flex",
        "layout/advanced-grid",
        "layout/advanced-multicol",
        "layout/advanced-table",
        "layout/continuous-fragments",
        "layout/float-clear-paint",
        "layout/grid-sizing",
        "layout/positioning-paint",
        "responsive/media-viewport",
        "responsive/print-page",
        "typography/alignment-decoration",
        "typography/font-selection",
        "typography/whitespace",
        "typography/wrapping",
    ] {
        let expected = format!("PASS {id}");
        assert!(output.lines().any(|line| line == expected), "{output}");
    }
    assert!(output.ends_with(
        "SUMMARY PASS=87 FAIL=0 XFAIL=0 XPASS=0 UNSUPPORTED=6 SKIP=0 ERROR=0 INCOMPLETE=2\n"
    ));
}

#[test]
fn at6_cache_diagnostics_are_opt_in_and_keep_the_assembly_report_stable() {
    const CACHE_DEBUG: &str = "BORROWSER_HTTP_CACHE_DEBUG";
    let elsewhere = tempfile::tempdir().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"));
    command
        .arg("assembly/simple-document")
        .current_dir(elsewhere.path());

    let ordinary = command.env_remove(CACHE_DEBUG).output().unwrap();
    assert!(ordinary.status.success());
    assert!(
        ordinary
            .stdout
            .starts_with(b"PASS assembly/simple-document\n")
    );
    assert!(
        ordinary.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&ordinary.stderr)
    );

    let traced = command.env(CACHE_DEBUG, "1").output().unwrap();
    assert!(traced.status.success());
    assert_eq!(traced.stdout, ordinary.stdout);
    let diagnostics = std::str::from_utf8(&traced.stderr).unwrap();
    assert_eq!(
        diagnostics.lines().collect::<Vec<_>>(),
        [
            "[net][req=1][html][stage=http-cache][mode=default] lookup=miss reason=NoEntry",
            "[net][req=1][html][stage=http-cache][mode=default] store=Stored",
        ]
    );
}

#[test]
fn aj10_local_selection_and_write_failure() {
    let exe = env!("CARGO_BIN_EXE_borrowser-conformance");
    let bad = Command::new(exe)
        .args(["--suite", "assembly", "canvas/root"])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));
    assert!(!String::from_utf8(bad.stdout).unwrap().contains("SUMMARY"));
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let failed = Command::new(exe)
        .arg("assembly/simple-document")
        .stdout(writer)
        .output()
        .unwrap();
    assert_eq!(failed.status.code(), Some(2));
    assert!(
        String::from_utf8(failed.stderr)
            .unwrap()
            .contains("code=assembly.write case_results=publication_failed")
    );
}

#[test]
fn ak10_images_inventory_exact_selection_and_determinism() {
    let run = |args: &[&str]| {
        let dir = tempfile::tempdir().unwrap();
        Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
            .current_dir(dir.path())
            .env_remove("BORROWSER_CHROMIUM_EXECUTABLE")
            .args(args)
            .output()
            .unwrap()
    };
    let args = ["--suite", "images"];
    let first = run(&args);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stdout)
    );
    support::assert_local_summary_exit(&first);
    let text = std::str::from_utf8(&first.stdout).unwrap();
    assert_eq!(text.matches("PASS images/").count(), 8);
    assert_eq!(text.matches("  images: ").count(), 8);
    assert!(text.contains("GROUP images/static-media PASS=8 FAIL=0 XFAIL=0 XPASS=0 UNSUPPORTED=0 SKIP=0 ERROR=0 INCOMPLETE=0"));
    assert_eq!(
        std::str::from_utf8(&first.stderr).unwrap().lines().count(),
        3
    );
    let next = run(&args);
    assert_eq!(
        (first.stdout, first.stderr, first.status),
        (next.stdout, next.stderr, next.status)
    );
    let single = run(&["--suite", "images", "images/unsupported"]);
    assert!(single.status.success());
    let text = String::from_utf8(single.stdout).unwrap();
    assert_eq!(text.matches("PASS images/").count(), 1);
    assert!(text.contains("PASS images/unsupported"));
    assert!(!text.contains("PRIVATE"));
    for id in ["images/unknown", "assembly/base-url"] {
        let bad = run(&["--suite", "images", id]);
        assert_eq!(bad.status.code(), Some(2));
        assert_eq!(
            bad.stdout,
            format!("ERROR command: test identity {id:?} is not in suite images\n").as_bytes()
        );
        assert_eq!(
            bad.stderr,
            format!(
                "RUN_ERROR scope=invocation errors=1 origin=harness code=fixture.selection case_results=not_published\n\
                 REPRO command: cargo run -q -p borrowser-conformance --locked -- '--suite' 'images' '{id}'\n"
            )
            .as_bytes()
        );
    }
}
