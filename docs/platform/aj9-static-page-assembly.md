# AJ9 — Certified static page assembly

AJ9 merged in [PR #1495](https://github.com/joris97jansen/borrowser/pull/1495)
at `5e386812655bf85fda93a4a13464f23c7bb15928`. [Issue #1140](https://github.com/joris97jansen/borrowser/issues/1140)
is closed. [Master CI 48104786872](https://github.com/joris97jansen/borrowser/actions/runs/48104786872)
reports successful AJ9 debug, optimized and final qualification for that baseline.

AJ9 observes the existing production path. The accepted HTML response and completed
body feed the streaming parser; Browser commits a parser-created document and its
addressing; AJ8 supplies the ordered stylesheet slots; AF resolves and computes
style; AC plans, lays out, paints and retains artifacts; egui completes one
accepted frame. No assembly cache or second renderer is introduced.

## Certificate and ownership

`Tab::render_observed_frame` is available under `browser/conformance-observation`.
It uses the ordinary `ui_content_inner` render path and owns one egui begin/end
pass. `CompletedPageFrame<'tab>` borrows the originating `Tab`, owns its
frame-local draft and actual `egui::FullOutput`, and keeps its existing
document/style/layout/output accessors. `assembly()` derives a borrowed
`StaticPageAssemblyObservation<'frame, 'tab>` while that frame is alive.
Production-default loading, CSS and retained rendering remain authoritative.

The certificate requires the active nonempty document request; accepted response,
complete body, finalized parser and decoder evidence; committed current DOM
handle/version/mode/addressing; a reconciled selected stylesheet set with
terminal dependencies; and `StaticInputSettlement::SettledInputsOnly` before and
after the frame. The same request, DOM handle/version/mode must survive the pass.
The pass must return `Rendered`, a frame-local draft and its actual execution
trace, a nondiscarded `FullOutput`, and no pending relevant follow-up work.
PageState validates clean current style/layout/paint keys, retained artifacts,
and matching CSS selector environments. Reused matching artifacts are valid.
Queued work, previews, discarded passes, stale keys or old request identities
cannot certify. A pending non-replacing navigation does not revoke the settled
old active page; its result must never be attributed to the pending request.

The certificate means the retained rendering pipeline accepted the current
static page for an egui pass. It does not assert GPU presentation, a pixel-exact
screenshot, HTML readiness/load-event semantics or execution of scripts.

AF's dependency index is independent of the validity of already computed style.
CSS reports `Complete` or `ConservativeUnavailable` through a CSS-owned getter.
Browser exposes `Current`, `Missing`, `IncompatibleKey` and
`IncompatibleEnvironment` dependency evidence without using a mismatched index
as current proof. A current conservative index remains a valid certificate and
selects safe future full invalidation. Missing/incompatible dependency metadata
does not cause eager style recomputation or falsely reject valid current style;
the computed-style artifact and environment are checked separately.

## Structured evidence

The borrowed assembly view exposes the existing parsed-document lifecycle and
simple borrowed current URL/base/origin facts, ordered AJ8 stylesheet entries, frame-local element
styles, retained resolved/computed document styles, dependency evidence, the
same-pass `RenderFrameExecutionTrace`, accepted retained layout and paint
artifacts, and actual `FullOutput`. `AssemblyObservationError` distinguishes
typed unavailable, inconsistent, allocation, output-limit and counter failures.
`FrameObservationError::Style` retains `css::ComputedStyleResolutionError`.
AG and other feature-gated tooling can consume structured evidence without
parsing snapshot text.

The optional rich `assembly().addressing()` accessor calls the existing
`observe_document_addressing()`: it discovers ephemeral HTML and CSS reference
vectors and can allocate or fail. Certification and `snapshot()` do not invoke
that discovery pass. The current response, body, redirect, encoding, base and
decoder facts in `document-load` come from the already retained document load,
parsed-document report and address state.

The producers remain separate:

| Evidence | Authoritative producer and limitation |
| --- | --- |
| HTML diagnostics/decoder | Terminal parser report and decoder evidence. Counts are exact or lower bounds; retained and producer-dropped events remain distinct. Unavailable is never zero. |
| Stylesheet acquisition/decoding/installation/receipt | AJ7/AJ8 slots and fetch/runtime outcomes. Failure and absence are not fabricated successful CSS. |
| CSS parse | CSS-owned parse completion, retained diagnostics, emitted count and producer omission. Limited parses do not contribute. |
| AF resolved/computed style | Existing PageState retained style pair and frame-local computed element values. Collection/matching/cascade diagnostic debug APIs remain separate on-demand evaluators and are not run to certify. Style-attribute parse diagnostics are not retained in the frame. |
| Dependency/invalidation | Current CSS-owned dependency availability and Browser compatibility facts. This is future invalidation evidence, not a second style result. |
| Render/final output | Actual AC trace, retained layout and paint artifacts and egui `FullOutput`. |

The redacted `static-page-assembly: 1` snapshot is an internal regression
contract. It admits at most 16 KiB, 64 stylesheet rows, 16 computed rows, 16
direct-source layout rows, 16 paint primitive rows and 16 selected opaque output
fill rows, with reserved metadata/footer space. Rows use fixed bounded scratch
and checked accounting; source allocation is fallible. The snapshot reports
omitted rows/diagnostics and lower-bound traversal flags. CSS parser-dropped
diagnostics are shown separately from formatter omissions, including an exact
count of sheets whose CSS producer reported diagnostic omission rather than a
fabricated count of missing diagnostic events. It excludes authored
markup/CSS/text, URLs, ports, headers, bodies, raw IDs, timestamps and
platform-dependent text metrics. Local sheet ordinals and relative slot offsets
preserve document and sparse source order; semantic render phase order is retained.
The computed rows show retained resolved color/background/display provenance and
computed color/background/display values. Their `element-local` ordinal is
derived from the frame's element order, while a layout/paint `None` means a
non-element source or an element outside the sampled 16. Paint rows are
artifact-tree traversal, not a global compositing sequence. Geometries use
finite lossless round-trip `f32` formatting; visited nonfinite geometry is a
typed inconsistent-evidence error, never silently rounded into a valid row.

Layout geometry comes from `RetainedBoxView`, paint colors/rectangles from
`PaintPrimitive::Background(PaintBackground)`, and output fills from the actual
accepted `FullOutput`. Output fill order is the actual egui shape order. A
size/color match is labelled only as a paint candidate because an unrelated UI
rectangle could coincide; the uncorrelated white UI background is explicitly
`unattributed-egui`. If paint sampling or traversal is bounded, candidate
correlation is a lower bound. Fixture assertions independently match a target
DOM node's computed style, layout box, retained background and same-size/color
actual egui fill. The no-author golden uses an empty `p` to prove UA block
layout without platform-dependent text geometry or a false document-paint
claim. A separate actual-worker subcase asserts target-sourced black retained
text paint and an actual egui text shape without pinning font metrics. The
output projection is not a GPU pixel claim.

## Worker ownership and evidence

The additive `start_*_runtime_joinable` entrypoints return owned dispatcher
handles. Existing `start_*` signatures still detach those same dispatcher
bodies. The network dispatcher does not own every per-request fetch thread.
AJ9 fixtures therefore require terminal fetch/CSS events, released server
barriers, explicit active-request cancellation and applicable CSS aborts,
sender retirement, dispatcher joins, event-channel disconnection,
bounded connection joins and listener refusal after shutdown. An early
retirement fixture checks the routed cancellation and CSS abort identities.
Error, timeout and panic cleanup
are attempted on the failure path and verified on successful qualification;
uncertain cleanup fails the case. The supervised
optimized probe runs `success` and `pending`: the latter first rejects an
actual pending CSS dependency with `IncompleteDocument`, then accepts the
completed page. Both modes use explicit results under panic=abort.
Its terminal marker reports aggregate cleanup because per-dispatcher outcomes
are checked internally before success. On a timeout an unfinished thread cannot
be claimed joined; the case fails and optimized supervision owns process-group
retirement. The local test guard makes a bounded best-effort retirement attempt.

The 15 actual-worker cases cover no author CSS, inline/attribute/external
sources, multiple sheets, two opposed real completion schedules, inactive and
deferred inputs, partial and total external failure, empty CSS success, CSS and
HTML recovery, redirect/base addressing and inert script presence. The three
goldens pin no-author, mixed-order and recovered-error output. The AJ9 debug
helper requires exact listed/executed Browser inventories (4 default, 13
observation-feature tests) and exactly one marker per named case. The separate
limited-parse invariant uses a CSS-owned `ResourceLimited` parse
with a narrowed test limit at Browser's existing install boundary, after an
actual fetch. It is not counted as a pure actual-worker fixture marker.
Local receipts fingerprint tracked and new untracked source bytes and modes;
the debug evidence binds command records, raw logs, exact listed/executed
inventories, case markers, snapshots and identity in separately required files.
Hosted receipts
add clean integration SHA/tree and workflow/run/attempt identity. The existing
release lane also retains an exact Cargo build command/duration/source/binary
receipt and its raw build log, then binds the receipt hash into the optimized probe receipt. The existing CI
final barrier gains fail-closed AJ9 debug and optimized artifact identities.
Hosted debug/release runs were pending at the local-candidate checkpoint.
The merged baseline qualification is recorded above.

AJ10 (#1141) owns AG resource-backed fixture infrastructure, broader
conformance corpus and [Milestone AJ closeout](aj10-static-page-assembly-closeout.md). AJ9 does not add image/font/media
loading, recursive imports, full media or stylesheet-set evaluation, CSSOM
mutation, cache/cookies/history redesign, CORS/CSP/mixed-content, JavaScript,
parser-blocking scripts, `document.write`, full event-loop/load-event semantics
or physical presentation qualification. AWS is not needed.
