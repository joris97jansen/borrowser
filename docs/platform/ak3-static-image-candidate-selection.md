# AK3 static HTML image candidate selection

[Issue #1144](https://github.com/joris97jansen/borrowser/issues/1144) adds
Browser-owned selection and unissued image jobs over the
[AK2 discovery inventory](ak2-html-image-candidate-discovery.md). It implements
the selection boundary in the [AK1 contract](ak1-image-media-resource-loading-contract.md).

## Supported environment and source sets

DPR is fixed at 1.0. Selection uses no viewport dimension, zoom, device scale,
cache preference, or dynamic reevaluation. HTML's
[source-set update](https://html.spec.whatwg.org/multipage/images.html#updating-the-source-set)
uses the first eligible preceding direct picture source for each image. AK3 uses
the bounded AK2 source prefix and keeps its picture and img declarations separate.
Each examined declaration preserves AK2 malformed-entry recovery.

Width descriptors are explicitly deferred before constructing the supported
set. Density peers remain eligible, and width-only declarations can yield to
another picture source or the img fallback. Sizes stays unevaluated. A full
implementation would parse the source sizes and divide each width by the
applicable source size. This subset follows the structure of the HTML
[no-sizes parser path](https://html.spec.whatwg.org/multipage/images.html#parsing-a-srcset-attribute)
while retaining AK2's exact width facts for diagnostics.

For an img's own set, a nonempty src participates if the supported parsed set
has no explicit 1x. Omitted descriptors and admitted src then normalize to 1x.
The first candidate at each equal density survives. The lowest density meeting
DPR wins, or the largest density if all are below DPR. AK2's finite nonnegative
density values, including canonical zero and subnormals, remain intact.
[Construction](https://html.spec.whatwg.org/multipage/images.html#creating-a-source-set-from-attributes) ·
[Normalization](https://html.spec.whatwg.org/multipage/images.html#normalizing-the-source-densities) ·
[Selection](https://html.spec.whatwg.org/multipage/images.html#selecting-an-image-source)

Missing, empty and HTML ASCII-whitespace-only source media are unconditional.
All other media forms, including explicit all, are deferred as a subset
restriction. A missing type is unrestricted and an exactly empty type is
ineligible. AK3 supports bare PNG and JPEG MIME essences, using HTTP token
syntax, HTTP boundary whitespace and ASCII case-insensitive comparison.
An invalid essence, unsupported bare essence and valid essence with a
semicolon suffix each have a separate classification. A semicolon suffix
is deferred without validating its parameters. The authored capability is
independent of Cargo feature unification and AI response MIME.
[HTML media microsyntax](https://html.spec.whatwg.org/multipage/common-microsyntaxes.html#media-queries) ·
[MIME parsing](https://mimesniff.spec.whatwg.org/#parsing-a-mime-type) ·
[HTTP whitespace](https://fetch.spec.whatwg.org/#http-whitespace)

## Selection, document identity and job handoff

The normal Browser build exposes the internal
[Tab::plan_image_fetches](../../crates/browser/src/tab/parsed_document_observation.rs).
It uses the same committed DOM and authoritative address admission as AK2 and
AJ6. An absent or prepared-only document yields no batch. A coherent committed
document with zero images yields a complete empty batch. Missing active
generation on a committed tuple is an inconsistency. Accepted previews,
completed documents and retained failed previews use their current committed
DOM and base. A pending navigation uses the still-active document until
activation clears it. The production selector accepts a borrowed Tab and
derives its DOM, identity and address state from one admitted input with
private fields. The helpers that assemble a batch from decomposed inputs
remain private to selection and its component fixtures.

The [batch](../../crates/browser/src/page/image_discovery/selection.rs) owns
one AK2 inventory and compact decision records. Its borrowed document stamp
carries the Tab ID, installed navigation generation, DOM handle and version,
and reference to the document URL, origin and frozen or fallback base.
Borrowed job views cannot cross a Tab mutation, including same-document URL
changes that can preserve the numeric stamp. Jobs retain the image owner,
selected-source element, occurrence and candidate ordinal, normalized density,
and complete selected address through read-only accessors. The job and
document association fields are private. AK6 can use selected-source
provenance for the later dimension source decision.

Once a syntax-valid candidate wins, its AH result is retained. Failed,
deferred, reserved and unsupported retrieval outcomes yield zero jobs for
that owner. An AH-supported address yields one unissued job, including
credentialed HTTP(S) addresses that AI can reject later. The complete URL
retains its fragment. A later consumer can derive the fragmentless AH
retrieval key explicitly. AK3 creates no keys and preserves owners and
densities even when addresses or retrieval keys are equal. Whitespace-only
nonempty src participates with its exact AH result. The incumbent img src
loader still trims it.

AK4 can use the typed jobs to prepare owned request work while borrowing
the batch, then release the borrow before dispatch. AK3 leaves the incumbent
image loader, stylesheet acquisition and AJ settlement, and retained render
paths untouched. Its planner creates no requests, issues no commands and
starts no workers. [HTML selected-URL processing](https://html.spec.whatwg.org/multipage/images.html#updating-the-image-data)

## Work, storage and diagnostics

AK3 admits at most 8,192 inventory occurrences, 4,096 groups, 4,096 source
evaluations, 4,096 owner results/jobs/fallback inspections, 16,384 responsive
entry visits, and 10 MiB of reached media and type strings. It retains one
decision per source or candidate entry. Each group evaluates only the prefix
through its first eligible source. An owner compares the winning source
position with its prefix length in constant time.

One reusable ranking buffer is capped at 1,025 ranks per set and 20,480
aggregate ranks. The maximum combined entry, fallback and linear rank
visits is 40,960. In-place sorting adds O(q log q) work for a set of q ranks.
The parser-backed stress case records 65,536 links across 4,096 owners and
16 source declarations. It visits 16,384 entries and evaluates 16 sources,
with 16,384 admitted ranks, 1,024 sorted rank visits and zero fallback
inspections. All 4,096 jobs borrow the one long winning source address.

The vector payload ceilings are 794,648 bytes at peak and 704,512 bytes in
the returned batch. These use upper record sizes of 48, 64, 16, 1, 8 and
24 bytes for source, owner, group, entry, job and rank records respectively.
On the local validation target the records measure 40, 48, 16, 1, 8 and
24 bytes, for worst-case requests of 663,576 and 573,440 bytes. Requests are
based on admitted input, with allocator overhead separate. Group and rank
storage is released before returning. There are zero new owned URL, key,
authored-string or AH diagnostic copies. The AK2 inventory brings its own
16 MiB address payload and diagnostic limits.

Limits and checked arithmetic are verified before work and capacity requests.
Reservations are fallible. Excess work, overflow, inconsistent links or
reservation failure terminates the operation without returning a successful
prefix. The outcome cannot change the committed page.

The redacted projection uses the same typed operation. Its limits are 16 KiB
total, 1 KiB reserved footer, 1 KiB row scratch, 64 structural rows and 32
diagnostic rows. It projects shared evidence once, omits private URLs and
authored values, and uses snapshot-local ordinals. The footer distinguishes
a complete batch with omitted rows, an empty batch, absent inputs and semantic
failure. Output allocation or footer failure is a separate formatter error.

The batch's borrowed declaration and entry views join each decision to its
AK2 provenance, entry position, authored candidate ordinal, syntax notices,
descriptor kind, and typed AH result. A separator has a position and no
candidate ordinal. Malformed syntax remains visible even when the candidate
was unconsidered. Width is exposed as typed deferral. AK2 retains the exact
width digits for future source-size processing. Sizes exposes missing, empty
and borrowed present values. The owner exposes fallback addressing even when
that fallback lost, and lazily walks its validated preceding-source prefix
with shared gate outcomes and owner-relative selected, rejected or bypassed
precedence. These views add no retained records. The redacted projection
reads the same joined declaration, candidate and fallback evidence.

## Qualification

The local candidate passed all 12 selection and five publication regressions
with and without Browser's conformance-observation feature, along with 44
existing AK2, AH, AJ, resource association and AI control executions. Rust
formatting and warning-denied standalone Browser Clippy passed in the
required configurations. An external sibling-module compiler probe verifies
that an ordinary consumer can read jobs and evidence, and that mismatched
input, fabricated or mutated job fields, and a job borrow crossing Tab
mutation are rejected. The source-bound review packet records the exact
commands, inventories and toolchain. The hosted AI2 local-file worker smoke
and complete source-bound CI qualification remain the later PR gates. AWS
is unnecessary. AK10 owns the dedicated AK conformance corpus.
