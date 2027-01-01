# AQ10 responsive rendering and print closeout

Milestone AQ lets the same static document render under different viewport
sizes, device pixel ratios, and screen or print targets. Browser publishes
typed environment facts before Style. CSS owns media parsing, rule activation,
cascade, and viewport length computation. Layout consumes computed values and
supplied page geometry. Paint consumes Layout fragments and produces the
static output. Browser coordinates retained artifacts across the phases.
[Milestone AQ](https://github.com/joris97jansen/borrowser/milestone/103) ·
[AQ ownership contract](aq1-responsive-rendering-contract.md) ·
[Remaining gaps](../engine-feature-gap-tracker.md#aq10-responsive-and-print-closeout-1215)

## Environment, media, and viewport lengths

The environment records the outer CSS-pixel viewport, effective DPR, medium,
optional color depth, and optional print page box and margins. Screen queries
use the outer viewport, before incidental scrollbar consumption. Print
queries use the supplied page box. A print target without a box can match
`print`; dimensional facts and printer resolution are unavailable. A
document-local generation advances when effective facts change.
[Environment fields and generations](aq2-rendering-environment.md)

CSS retains the typed query list, source spans, and diagnostics with each
`@media` group. The supported subset includes `all`, `screen`, and `print`,
comma-separated alternatives, scoped conjunctions and modifiers, width and
height tests, scoped width ranges, orientation, aspect ratio, resolution, and
color when the engine has those facts. A square is portrait. Only a true
condition activates a group, and every enclosing group must allow its
children. Active declarations retain their normal source order and cascade
priority. Unknown and unsupported features remain indeterminate through
negation. Malformed members recover as `not all`, and an incomplete list
cannot activate a matching prefix. HTML stylesheet `media` attributes retain
the AJ8 admission policy and nonblank values remain deferred.
[Media parser](../css/aq3-media-query-parser.md) ·
[Evaluation and collection](../css/aq4-media-query-evaluation.md) ·
[Media Queries 4 §§2–6, February 2026](https://www.w3.org/TR/2026/CRD-mediaqueries-4-20260219/)

CSS resolves `vw` and `vh` from the outer screen width and height, and `vmin`
and `vmax` from the smaller and larger dimension. Each unit represents one
percent of its basis. Supported declarations carry their dependency into
computed Style. Layout sees absolute CSS pixels and continues to resolve
percentages and used sizes. With no available screen basis or in print,
affected declarations fall back through the normal cascade.
[Viewport length properties and bounds](../css/aq5-viewport-units.md) ·
[CSS Values 4 §6.1.2, March 2024](https://www.w3.org/TR/2024/WD-css-values-4-20240312/#viewport-relative-lengths)

## Retained rendering and responsive images

Browser checks Style compatibility against the current media and viewport
inputs before accepting retained work. An eligible media group conservatively
binds Style to its media projection even when the group is inactive.
Viewport-derived winners carry exact dimension dependencies. Computed impact
and independent viewport changes determine Layout and Paint work. Screen DPR
and atlas-capacity changes can refresh measurement and Paint. A print
margin-only change can preserve Style while rebuilding page geometry and
Paint. Repeating settled inputs preserves the environment generation and
reuses compatible artifacts. Failed preparation leaves required work pending.
[Retained environment invalidation](aq2-rendering-environment.md#generation-and-invalidation)

Responsive `img` and `picture` selection uses the same media evaluator and
effective DPR. The static subset supports density descriptors, width
descriptors normalized against supported `sizes` arms, and supported decoder
types for picture sources. Browser reconciles the winner before Style and
preserves compatible resource attachments. Changed selections feed authored
hints and intrinsic metadata into Style and Layout, and Paint uses only
entitled decoded images. Fetch and decode failures leave a typed outcome for
the selected source. They do not promote a losing candidate.
[Responsive image ownership and bounds](aq7-responsive-images.md) ·
[HTML Living Standard, image source selection](https://html.spec.whatwg.org/multipage/images.html#selecting-an-image-source)

## Single-page print output

CSS parses top-level unqualified `@page` size and margin declarations and
records unsupported page constructs. The print target's supplied values
determine used page geometry while the page cascade is deferred. Layout uses
the margin-reduced page area as the initial containing block and constructs
one fragmentainer when the supplied page geometry is representable. It
carries AN9 box and line fragments, candidate break boundaries, and supported
computed break metadata. Under print without usable page geometry, Layout
uses continuous geometry and produces zero page fragments. Paint draws a
white sheet, translates document primitives to the content-area origin, and
clips to the visible area and sheet. Print-specific CSS changes element
styles through ordinary media evaluation.
[Page rules and target facts](aq8-print-page-context.md) ·
[Layout and Paint integration](aq9-single-page-print-output.md) ·
[CSS Paged Media 3 §3, September 2023](https://www.w3.org/TR/2023/WD-css-page-3-20230914/#page-model) ·
[CSS Fragmentation 3 §§2–4, December 2018](https://www.w3.org/TR/2018/CR-css-break-3-20181204/#fragmentation-model)

## AG fixtures and internal snapshots

The existing AG phase catalogue discovers the two `responsive/` fixtures.
At 640 × 480 CSS pixels and DPR 1, each compares selected screen styles and
fixed box geometry against authored expectations. Browser regressions reuse
those documents under different environments. The existing AG image fixture
provides local acquisition, decoding, intrinsic geometry, and Paint evidence
at the baseline. Its Browser regression adds viewport and DPR reselection.
[AG execution and observation scope](../../crates/conformance/README.md#aq10-responsive-and-print-fixtures)

| Fixture | AG evidence | Browser regression |
| --- | --- | --- |
| [`responsive/media-viewport`](../../crates/conformance/fixtures/responsive/media-viewport.fixture.json) | Screen color, aspect-ratio background, and fixed panel rectangle at the joint width and height boundary. | Height-only and width-only resize, square and portrait orientation, typed media AST and evaluation, active and inactive rules, unknown and unsupported features, all four viewport units, and settled work reuse. [Snapshot](../../crates/conformance/fixtures/responsive/media-viewport.snap) |
| [`responsive/print-page`](../../crates/conformance/fixtures/responsive/print-page.fixture.json) | Screen color and rectangle from the same document whose second style block contains print-specific rules. | Screen-to-print, print without a page box, margin-only changes, return to screen, parsed `@page`, environment generations, phase plans, page fragments and break boundaries, and screen versus print Paint primitives. [Snapshot](../../crates/conformance/fixtures/responsive/print-page.snap) |
| [`images/responsive`](../../crates/conformance/fixtures/images/responsive/page.fixture.json) | Local image selection, acquisition, decoding, and used output for density and picture candidates. | Crossing the picture source's width boundary selects a different source. Increasing DPR selects a different density candidate, and an unchanged frame issues no additional request. [Snapshot](../../crates/conformance/fixtures/responsive/image-selection.snap) |

The snapshots are internal regression contracts. Paint evidence consists of
semantic geometry and primitives. The shared AG projection is limited to
the selected screen observations. Print frames and repeated environment
changes are exercised by the local Browser tests.

## Extension points

- AR can use current computed Style and Layout after environment invalidation
  to place native controls and handle focus in screen frames.
  [AR forms and input contract](../platform/ar1-forms-inputs-focus-native-interaction-contract.md)
- AS can consume the environment-specific rendered structure and visible
  geometry when projecting semantics and input modality.
  [Milestone AS](https://github.com/joris97jansen/borrowser/milestone/105)
- AT can reuse validated bytes under cache policy while preserving the
  responsive candidate's resource identity and each owner's attachment authority.
  [AT HTTP cache and storage contract](../platform/at1-http-cache-cookies-storage-contract.md)
- AU can add real-world fixtures for environment-sensitive compatibility and
  prioritize missing grammar and stylesheet admission from observed differences.
  [Milestone AU](https://github.com/joris97jansen/borrowser/milestone/107)
- AV can key retained display lists and damage tracking to compatible
  environment, Layout, and Paint artifacts, including the print page clip.
  [Milestone AV](https://github.com/joris97jansen/borrowser/milestone/108)
- A future container-query milestone can give CSS explicit query-container
  facts and dependencies from Layout. Its contract needs containment,
  evaluation ordering, and cycle handling for size and style queries.

Complete Media Queries Level 4/5, full responsive-image compatibility,
container and style queries, and full paged media remain open. The gap tracker
records the remaining viewport, API, device emulation, and print work.
[AQ gaps](../engine-feature-gap-tracker.md#aq10-responsive-and-print-closeout-1215)
