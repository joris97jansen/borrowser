# AQ1 Responsive rendering, media, viewport and print contracts

## Baseline

[Issue #1206](https://github.com/joris97jansen/borrowser/issues/1206) is
documentation only. [Milestone AQ](https://github.com/joris97jansen/borrowser/milestone/103)
aims to render the same static document under different viewport sizes, pixel
densities and screen or print targets. Browser supplies one consistent set of
facts to all consumers. CSS decides which styles apply. Layout and Paint
produce geometry and output for that target.

**Current frame order.** The [Browser view](../../crates/browser/src/view.rs)
calls [prepare_page_frame](../../crates/browser/src/rendering/frame.rs)
before entering the viewport. In
[PageState::prepare_style_phase_for_frame](../../crates/browser/src/page/style_phase.rs), `ensure_retained_style_artifacts` first reuses or computes
style. Browser then calls `derive_render_work_plan`, captures the retained
Layout and Paint key seeds and any existing artifacts, and builds the
borrowed style tree. This order matters even when no new DOM events arrive.

[BrowserView owns frame-local viewport metrics](../../crates/browser/src/rendering/contracts.rs).
Only later does [execute_viewport_frame](../../crates/gfx/src/viewport.rs)
measure available width and a minimum content height inside the scroll area.
That minimum cannot establish the height for a media query.
GFX completes the Layout key with the measured width via `for_viewport_width`.
When the viewport returns both retained results, Browser completes the Paint
key from the returned Layout key via `for_layout_key`.
The renderer uses [pixels per point](../../crates/gfx/src/lib.rs) for backend output.

Broader media evaluation, live responsive image
acquisition and paged output remain gaps. The
[feature tracker](../engine-feature-gap-tracker.md) records current support.
[AQ4](../css/aq4-media-query-evaluation.md) defines the implemented conditional subset.

## Vocabulary

| Term | Meaning in Borrowser |
| --- | --- |
| Rendering environment | The Browser-owned set of target facts used together for rendering a particular document. |
| Viewport | The viewing region for continuous output. Its width and height are in CSS pixels, with scrollbar treatment specified for each use. |
| Layout viewport | The coordinate space and constraints for laying out the document. Content can extend beyond it, and backend surface dimensions can use different units. |
| Visual viewport | The portion visible after visual scaling and offset. Independent visual viewport behavior is deferred. |
| Device pixel ratio | Device pixels per CSS pixel at the applicable page zoom. Image candidate density and visual pinch scaling are separate quantities. |
| Media type | The active medium, such as screen or print. The query type `all` matches every medium. |
| Media feature | A named characteristic such as width or resolution with a CSS-defined value domain and matching rules. |
| Media query | A CSS condition that tests a medium, features or a logical combination of conditions. |
| Page context | The page box, margins, available page area and fragmentation constraints applicable to a page. |
| Print target | A selected destination for paged output with supplied page constraints. Matching a print rule alone does not create that destination. |
| Environment generation | Browser's version of the effective environment. It changes independently of frame count, document identity, stylesheet generation and retained render epoch. |

For the device pixel ratio (DPR) distinction, see
[CSSOM View §4](https://www.w3.org/TR/cssom-view-1/#dom-window-devicepixelratio).

## Ownership

| Owner | Inputs | Decisions and outputs | Boundary |
| --- | --- | --- | --- |
| Browser/runtime | Target, platform and GFX measurements, committed document and pending work | Owns current viewport size, DPR, active media type, supported feature values, environment generation, retained invalidation and environment debug snapshots | Supplies facts to CSS and consumes its impact classification. Never interprets query text. |
| CSS | Ordered stylesheet inputs, document semantics and environment facts | Parses and evaluates media queries, activates sheets and `@media` rules, cascades declarations, computes supported viewport lengths and classifies dependencies and property impact | Leaves scheduling, resource acquisition and used geometry to their owners. |
| Resource/Image loading | Ordered candidates, address context, viewport, DPR and CSS condition results | Selects supported candidates, coordinates acquisition and decode, supplies availability and intrinsic metadata | Leaves style decisions to CSS and used sizing to Layout. |
| Layout | Computed style, viewport, container and page constraints, measurement and replaced-element metadata | Determines used sizes, placement, line breaks and fragmentation geometry | Leaves target selection to Browser and drawing to Paint. |
| Paint | Current layout, computed visual data, eligible images and output target | Orders, clips and draws screen or print output, including supported pages and fragments | Cannot reflow content or choose page breaks. |
| AG | Declared fixture inputs, independent expectations and observations | Runs fixtures, compares supported projections and reports results | Cannot supply missing engine decisions or infer support from a reference capture. |

Layout, Paint and resource loading must not independently evaluate media queries.
They must not parse media conditions, activate rules, reconstruct the cascade
or maintain alternative CSS property-impact tables. The
[stylesheet transport runtime](../../crates/runtime_css/src/lib.rs) handles
delivery and decoding. CSS semantics stay in the CSS engine. These boundaries
extend the [phase contracts](../../crates/browser/src/rendering/tests/contracts.rs)
and [retained rendering contract](ac10-retained-rendering-runtime-closeout.md).

## Environment changes

**Today** a [viewport invalidation](../../crates/browser/src/rendering/invalidation.rs)
requests Layout and consequent Paint work. It leaves Style clean unless
another input has dirtied it. The
[retained style key](../../crates/browser/src/rendering/lifecycle.rs) uses
the identity domain and style-input and stylesheet generations.
[SelectorMatchingEnvironment](../../crates/css/src/selectors/matching/environment.rs)
carries the parser's document mode. Reuse requires clean style, a matching
key and a compatible matching environment.

**AQ requires the following sequence.**

1. Browser establishes a coherent set of target facts **before** checking
   dependent style reuse, computing values or selecting resources. Measuring
   width after style preparation would be too late. Require finite,
   nonnegative dimensions, a finite positive DPR and consistent page
   constraints. Preserve unavailable and unsupported facts explicitly.
   A known zero width remains zero for a width comparison. Handle degenerate
   ratios under the feature's rules without unchecked division.
2. Compare effective facts within the active document and target context.
   Equal inputs preserve the generation. A meaningful change advances it,
   even at constant width. Document replacement still starts a fresh
   identity domain. Equal dimensions cannot establish document continuity.
3. CSS determines which conditions and computed values depend on changed
   inputs. Include branches that could become active. AF9 indexes active
   candidates, so its selector index alone cannot establish that an inactive
   rule will stay inactive. Browser applies CSS dependency information to
   [retained style eligibility](ac5-retained-style-artifact-reuse.md).
   The retained key must cover relevant environment inputs through those
   facts or a compatible environment generation.
   Independently, [pass-local reuse](../../crates/css/src/computed/document/reuse.rs)
   must account for the relevant inputs or be disabled for affected values.
   Missing compatibility evidence requires conservative recomputation.
4. Reevaluate affected conditions and resolve affected styles. CSS reports
   [computed impact](../../crates/css/src/computed/impact.rs). Browser
   [combines that impact with dirty reasons](../../crates/browser/src/page/retained_render_state.rs)
   from the viewport, DOM, resources and input. A paint-only color change
   cannot cancel independent viewport Layout work. Unknown impact requires
   conservative Layout and Paint work. Reuse downstream artifacts only
   when their own inputs remain compatible.
5. Publish a coherent result. An older artifact can participate only with
   proof that it remains valid for the current facts. Record changes,
   reuse and fallback reasons in bounded debug observations.

For example, moving from 639.9 to 640.1 CSS px crosses a 640 px breakpoint
while staying inside GFX's 0.5 px change threshold and the same
[rounded Layout width key](../../crates/layout/src/retained.rs). CSS must
see the crossing. Height alone can affect `vh`, DPR alone can affect image
selection, and switching to print can change active rules at identical
dimensions. Conversely, a fixed style with no relevant dependency remains
eligible for reuse across resizes. See the existing
[resize guard](../../crates/browser/src/rendering/tests/perf_guards.rs)
and [independent dirty-state cases](../../crates/browser/src/rendering/tests/runtime_state.rs).

## CSS and stylesheets

**Today** Browser supplies raw optional media text, host eligibility, available
parses, opaque source IDs and sparse document order. The
[AF5 classifier](../../crates/css/src/cascade/integration/source.rs)
accepts missing, empty and ASCII-whitespace-only media. Every other value,
including explicit `all`, `screen` and `print`, is deferred and inactive.
[Rule collection](../../crates/css/src/cascade/integration/collection.rs)
evaluates internal `@media` blocks against established facts. A host-eligible external sheet can finish
acquisition and parsing while inactive. See
[AJ8 participation](../platform/aj8-ordered-static-stylesheet-set.md) and
[AF5 collection and source order](../css/af5-stylesheet-rule-collection-source-order-contract.md).

**AQ participation.** CSS evaluates nested media groups against the same
facts. HTML sheet attributes retain the separate eligibility rules above. A matching group contributes at its original
cascade position only when its enclosing conditions also match. Never
flatten a skipped block into unconditional declarations. A change in
participation alone preserves the eligible loaded parse, source identity
and order without a refetch. Keep host exclusion, unavailable or incomplete
parses and acquisition failure distinct from condition outcomes.
[CSS Conditional Rules 3 §2](https://www.w3.org/TR/css-conditional-3/#processing)
defines conditional application.

Under [Media Queries 4 §§2–6](https://www.w3.org/TR/mediaqueries-4/),
an empty media query list matches. A nonempty list matches if any query
matches. CSS must preserve the distinctions below when applying logical
operators and error recovery.

| Input | Meaning |
| --- | --- |
| A recognized type that differs from the active medium | A valid nonmatch, such as `print` on screen. |
| A syntactically valid unrecognized media type | The type does not match. Negating the whole query can therefore match. |
| An unknown media feature in a valid condition | The condition is unknown. Negating unknown leaves it unknown. Only a true result matches. |
| A malformed query in a media query list | Apply CSS recovery for that query as `not all`, preserving other valid list members. |
| A form deferred by Borrowser | Keep a distinct unsupported outcome. Never substitute Boolean false and accidentally activate content through negation. |

For supported features, CSS interprets width, height, orientation,
aspect-ratio, resolution and color using the corresponding target facts.
Continuous-media query dimensions include rendered scrollbars. At a 640 px
viewport width with a 625 px client width, `(min-width: 640px)` matches.
Neither client width nor scrollable content extent determines this test.

**Computed lengths.** [Current CSS lengths](../../crates/css/src/values.rs)
include [classic screen viewport units](../css/aq5-viewport-units.md). Under [CSS Values 4 §6.1.2](https://www.w3.org/TR/css-values-4/#viewport-relative-lengths),
`vw` and `vh` each represent one percent of the applicable width and height,
respectively. `vmin` uses the smaller basis and `vmax` the larger. Apply the
default large viewport basis and the specification's scrollbar rules.
Given an 800 CSS px width basis, `10vw` computes to 80 CSS px at both
DPR 1 and DPR 2. Distinct small, large and dynamic viewport variants are
deferred. CSS resolves supported viewport lengths at computed-value time.
Layout resolves remaining basis-dependent percentages and used sizes
against the applicable containing block.

Preserve [AF8 computed style ownership](../css/af8-computed-style-document-artifact-contract.md),
[AD7 impact classification](../css/ad7-css-owned-invalidation-impact-classification.md)
and existing parser, collection, work and diagnostic bounds. Propagate
resource-limit failures explicitly. An incomplete collection cannot prove
that a condition failed to match.

## Responsive images

**Today** [AK3 selection](../platform/ak3-static-image-candidate-selection.md)
uses fixed DPR 1.0, bounded density candidates and unconditional media only.
Width-based selection, `sizes` evaluation and general media matching remain
deferred. The [selector](../../crates/browser/src/page/image_discovery/selection.rs)
produces unissued jobs. The live path still
[binds img sources](../../crates/browser/src/page/image_sources.rs) and
[requests images](../../crates/browser/src/tab/discovery.rs) from `img[src]`.

**AQ handoff.** Start with the committed document, current owner, base and
ordered candidate inventory. Within `picture`, consider preceding sources
in tree order. Use the first eligible source, taking account of its
candidate set, the CSS media result and type support. If none qualifies,
use the image element's own set. Keep HTML
[source-set construction](https://html.spec.whatwg.org/multipage/images.html#creating-a-source-set-from-attributes)
and [source-set update](https://html.spec.whatwg.org/multipage/images.html#updating-the-source-set)
separate from [density normalization](https://html.spec.whatwg.org/multipage/images.html#normalizing-the-source-densities)
and [selection](https://html.spec.whatwg.org/multipage/images.html#selecting-an-image-source).
Width descriptors require a supported CSS source size before conversion
to density. Selection consumes applicable viewport and DPR facts and
preserves the chosen source, density and address outcome.

Source ineligibility, a failed selected address, acquisition failure and
decode failure have distinct outcomes. A broken selected URL gives no
automatic permission to retry another candidate. Preserve address and
origin checks, request admission, work and byte limits, cancellation and
retirement across [environment changes](https://html.spec.whatwg.org/multipage/images.html#img-environment-changes).

A valid shared decode can finish and remain reusable after its original
selection retires. Publishing it or invalidating the active document
requires an independently valid current attachment to that exact result.
A late completion cannot revive a retired binding or overwrite its
replacement. Under the [AK1 resource contract](../platform/ak1-image-media-resource-loading-contract.md),
the association supplies density-corrected natural dimensions to Layout.
Layout determines the used box. Paint draws the eligible artifact within
the supplied geometry.

## Layout and print

**Today** [LayoutPhaseInput](../../crates/layout/src/phase.rs) carries a
styled tree, available width, measurement and optional replaced-element
information. [PaintPhaseInput](../../crates/gfx/src/paint/mod.rs) borrows
Layout output. Existing [inline fragments](al1-normal-flow-layout-contract.md)
describe placements within lines. Pagination remains deferred.

**AQ print foundations.** Browser selects the print medium and supplies
target constraints. CSS evaluates print and universal rules in source
order alongside other applicable styles. Distinguish the physical sheet
from the CSS page box placed on it. Paged media queries use page-box
dimensions. Layout derives the page area after accounting for margins,
borders and padding. The page area establishes the initial containing
block for document layout.

For an 800 CSS px page box with 40 px margins on each side and zero
border and padding, the query width is 800 px and the available page area
is 720 px wide. See [CSS Paged Media 3 §3](https://www.w3.org/TR/css-page-3/#page-model)
and [CSS 2.2 §10.1](https://www.w3.org/TR/CSS22/visudet.html#containing-block-details).

The page area acts as a fragmentainer, a region that receives part of a
fragmented flow. The future AN fragmentation handoff belongs to Layout.
It determines breaks, continuation, line placement, used sizes and ordered
page and fragment geometry. Paint uses that geometry and target-specific
clips to draw each supported fragment in order. It cannot infer pagination
from screen coordinates. See [CSS Fragmentation 3 §2](https://www.w3.org/TR/css-break-3/#fragmentation-model).

## Evidence

Browser's AQ environment snapshot must record generation, viewport basis
and dimensions, DPR, medium, supported feature values and page constraints.
Correlate it with CSS query results, active sources and rules, viewport-unit
bases and computed values, runtime invalidation and reuse decisions, image
selection and availability, Layout page and fragment positions and Paint
output where supported. Preserve stable source and fragment order, bound
and redact diagnostics, and identify omissions. These snapshots are
internal regression contracts. They have no public API or rendering authority.

AG is the conformance harness for responsive and print fixtures. Its
[current inputs](../../crates/conformance/src/environment.rs) specify
640 × 480 CSS px. [AG2 capture](../conformance/ag2-local-chromium-capture.md)
uses unit device and page scale. [AG5 projections](../conformance/ag5-phase-comparison-projections.md)
distinguish client and configured dimensions. The fixed block geometry
cases exclude viewport-dependent sizes, and viewport-dependent font sizing
is unsupported in the style projection.
[AJ10 assembly](../platform/aj10-static-page-assembly-closeout.md)
checks accepted layout and artifact widths and records pixel scale.
Height is a request, without an accepted layout-height observation.
The [existing media fixture](../../crates/conformance/fixtures/assembly/unsupported-media/page.expected.json)
expects explicit `all` to remain `media-deferred`.

Future paired fixtures should vary one environment fact at a time for
the same document and assert the resulting participation, computed values,
geometry, image decisions or page output against independent expectations.
Adding a fixture does not automatically change
[AG8's reviewed suites](../conformance/ag8-deterministic-reporting-and-suites.md).
Unsupported, incomplete and expected-failure results remain
distinct from passes. Current captures establish no general responsive
or print coverage.

## Exclusions

AQ focuses on environment-sensitive static rendering. It excludes container
queries, ResizeObserver, JavaScript media APIs, CSSOM media APIs and
scroll-driven animations. Independent visual viewport changes, distinct
small, large and dynamic viewport units, browser UI viewport simulation,
dynamic browser UI viewport changes, device emulation and full responsive
browser automation remain deferred.

Print foundations exclude full paged media, complete print rendering,
full print UI, margin boxes, running headers and complete page floats.
