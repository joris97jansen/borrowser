# AM1 Text, fonts, line breaking and typography

## Scope

Milestone AM builds on [AL1 inline layout](al1-normal-flow-layout-contract.md#handoffs)
for static HTML and CSS. Given a line of text, the engine should be able to
explain which styles applied, which face supplied the metrics, where the line
could break, why it ended where it did and what Paint drew.

AM1 defines the architecture. The current pipeline below describes the
implemented subset. AM aims to add representative font and text properties,
deterministic font selection and measurement, segmentation for supported
scripts, whitespace handling, Unicode-aware break opportunities, more precise
line metrics, alignment and a consistent text paint handoff. Text transform
and decoration beyond underline depend on the subset later work can support.
The [feature gap tracker](../engine-feature-gap-tracker.md) records current
capabilities.

## Ownership

| Domain | Authority | Boundary |
| --- | --- | --- |
| CSS | Parses font and text properties, selects cascade winners, applies defaulting and inheritance, computes typed values and classifies property invalidation impact. | Leaves face matching to Text/Fonts and used geometry to Layout. |
| Text/Fonts | Builds selection requests from computed inputs, matches faces, applies supported fallback, segments text, extracts font metrics, measures text and supplies available glyph and run metrics, break opportunities and deterministic diagnostics. | Supplies data to Layout without choosing width-dependent line endings or fetching resources. |
| Layout | Owns inline formatting geometry, intrinsic contributions, line fitting, line boxes, line-height application, baseline placement, text alignment and positioned fragments with decoration context. | Consumes computed policy and measurement inputs without interpreting declarations. |
| Paint | Consumes positioned text fragments and decoration metadata, produces text and decoration paint operations and determines final visual ordering within the stacking and clip rules. | Leaves line construction and placement to Layout and font matching policy to Text/Fonts. |
| Browser/runtime | Coordinates invalidation, work scheduling, retained layout and paint lifetimes, reuse and cross-phase debug snapshots. | Uses CSS impact and phase-owned artifacts without duplicating property rules or repairing geometry. |
| Future resource loading | Integrates web font fetches with request admission, origin and response policy, bounded resource handling, cancellation, failure and resource lifetime. | Delivers eligible resources for matching. Discovery alone grants no permission to fetch. |

Text/Fonts names an AM responsibility. Today's [rendering contract](../../crates/browser/src/rendering/contracts.rs)
assigns the measurement interface to Layout, and GFX provides the adapter.
This contract requires no particular crate split or backend.

## Vocabulary

| Term | Meaning in Borrowser |
| --- | --- |
| Text node | A DOM object with identity and a source string. Wrapping leaves both intact. |
| Text run | A logical span of text with compatible processing inputs. A node can contribute several runs. The current inline participation tag alone does not establish run boundaries. |
| Shaping run | Text processed together under compatible face, script, direction, language and shaping settings, with the context needed to select and position glyphs. |
| Measured run | A span with advances and available metrics for a particular measurement environment. Its width contributes to fitting before placement. |
| Line-break opportunity | A boundary at which applicable text rules allow or require a break. Layout chooses among allowed opportunities and honors required breaks. |
| Line box | The Layout region for one formatted line, with its baseline, dimensions and ordered fragments. |
| Text fragment | The positioned piece of text on one line, with visual inputs and source mapping where available. A run can contribute to multiple lines. |
| Glyph run | An ordered sequence of glyphs for a face with advances, offsets and available source mappings. Several characters can form one glyph and one character can produce several glyphs. |
| Paint text operation | A semantic instruction to draw positioned text using resolved visual inputs in paint order. |

These are processing concepts. The current [DOM](../../crates/html/src/types.rs),
[inline types](../../crates/layout/src/inline/types.rs) and
[paint primitives](../../crates/gfx/src/paint/primitives.rs) represent only
part of this vocabulary. In particular, a measured width alone cannot recover
the glyphs that produced it.

## Current pipeline

### Inherited size and an active underline

Consider a block with `font-size: 20px` and `text-decoration-line: underline`
containing a span with the text “Hello” and no declarations of its own.

1. CSS follows the CSS Cascade Level 5 sections on Value Processing, Cascade
   Sorting Order and Defaulting for the modeled subset.
   [AF6](../css/af6-cascade-ordering-winner-selection-contract.md) selects
   winners, [AF7](../css/af7-specified-value-defaulting-source-resolution.md)
   resolves defaulting sources and [AF8](../css/af8-computed-style-document-artifact-contract.md#layout-and-paint-authority)
   supplies computed style to rendering. The [registry](../../crates/css/src/properties/data.rs)
   gives absolute `font-size` an initial value of 16px. The span inherits
   20px. Its non-inherited `text-decoration-line` computes to `none`.
2. The [styled tree](../../crates/css/src/computed/style_tree.rs) pairs the
   text node with the parent style. Layout's [inline context](../../crates/layout/src/inline/tokens.rs)
   carries the block's underline through the span. Descendant `none` leaves
   it active. AA5 decorates text fragments only, excluding atomic inline and
   replaced fragments. CSS Text Decoration 3 §2 distinguishes propagation
   through boxes from inheritance.
3. Layout's frame-local [TextMeasurer](../../crates/layout/src/text.rs)
   takes computed style and returns widths and line heights in CSS pixels.
   The [viewport](../../crates/gfx/src/viewport.rs) supplies
   [EguiTextMeasurer](../../crates/gfx/src/text_measurer.rs).
   It measures proportional egui text without wrapping, estimates space width
   using a nonbreaking space and fallbacks, caches that width by rounded font
   size and returns 1.2 times the size for normal line height. Layout approximates
   [ascent and descent](../../crates/layout/src/inline/metrics.rs) from
   shared synthetic metrics and accounts for leading. Callers with an
   inventory can use [AM4](am4-font-measurement-contract.md) to supply
   measured advances and font-table metrics through Layout's text input.
4. Layout [aligns fragments](../../crates/layout/src/inline/engine/line.rs)
   to the line baseline and keeps advance and paint rectangles distinct.
   It supplies fragment color, thickness and offset for the underline.
   Paint uses the paint rectangle's top plus ascent and baseline shift,
   then adds the underline offset. The rectangle supplies the horizontal span.

[Height refinement](../../crates/layout/src/inline/refine.rs) builds temporary
lines. Neither `LayoutPhaseOutput` nor retained layout boxes store those lines
or fragments. Semantic primitive generation, [immediate drawing](../../crates/gfx/src/paint/inline.rs)
and [hit testing](../../crates/layout/src/hit_test.rs) call Layout's
[`layout_inline_for_paint`](../../crates/layout/src/inline/engine/entry.rs)
for fresh placements. The semantic text primitive carries source, rectangle,
string, color and font size. Immediate drawing separately uses an egui
proportional font at the fragment's top left.

Both Paint paths follow [AA5 paint order](aa5-text-decoration-rendering-subset.md#paint-order)
for a visible underline. Text comes first, then the underline. CSS 2.2
Appendix E.2 places underlines before text. This ordering difference remains
a limitation of the current subset.

### Whitespace and narrow lines

In ordinary DOM flow, Layout collapses runs of ASCII space, tab, line feed,
carriage return and form feed. Pending space keeps the first segment's style
and context and stops at a block boundary. U+00A0 stays in the word even
though the adapter also uses it to estimate ordinary space width.
[Intrinsic sizing](../../crates/layout/src/inline/intrinsic.rs) and document
line fitting use the same normalized inline items. Layout drops collapsed
space at line edges, preserves unbreakable words across style boundaries and
honors inline HTML `br` breaks. A word wider than an empty line overflows.
[AL7 line construction](w7-inline-formatting-context-foundations.md#line-construction)

The separate [textarea path](../../crates/layout/src/inline/textarea.rs)
preserves hard breaks, records byte ranges and enables long-word splitting.
Its [prefix search](../../crates/layout/src/inline/breaker.rs) can advance
by one Unicode scalar even when nothing fits. Ordinary DOM fragments lack
those ranges. UTF-8 scalar boundaries alone guarantee neither grapheme
integrity nor Unicode line breaking.

## Handoffs and invalidation

### From computed style to a line

Under the AM contract, Text/Fonts turns typed computed font preferences into a
selection request and matches it against a font provider's available faces.
[AM3](am3-font-selection-contract.md) implements static face selection and
its diagnostics. [AM4](am4-font-measurement-contract.md) adds static font
metrics and unshaped run measurement. For fixed inputs and coverage,
fallback must be deterministic.
Record the chosen face and coverage, any missing requested face or glyph, the fallback
decision and any unavailable metrics separately. A usable fallback does not
prove that the requested face matched. CSS Fonts 3 §§5.2–5.3 cover matching
and cluster handling.

Layout coordinates whitespace processing across inline participants under
computed CSS policy. Text/Fonts supplies advances, available ascent and
descent metrics and break opportunities for the processed text through
typed inputs defined by Layout. Preserve source relationships
through collapse and segmentation where available. Intrinsic sizing and line
fitting must agree on the processed content, metrics and applicable breaks.
Layout applies available width, forced breaks and line-edge whitespace rules
before final alignment. See CSS Text 3 §§4.1, 5–6, Unicode UAX #14 §6 for
line breaking and UAX #29 §3 for grapheme boundaries.

CSS determines what inherits. For example, under CSS 2.2 §10.8.1 a 20px
parent with unitless `line-height: 1.5` passes the multiplier to a 10px
child, giving 15px. With `150%` the child inherits the computed 30px length.
These forms are implemented by [AM2](../css/am2-typography-property-foundation.md).
Layout combines used line height,
font metrics, the block's minimum line contribution and participating boxes
to determine the line box and baseline (CSS 2.2 §§9.4.2 and 10.8).
Layout passes positioned fragments and resolved decoration metadata to
Paint. Paint must draw with the face and advances used for placement.

### Reuse and failures

The [style phase](../../crates/browser/src/page/style_phase.rs) compares
computed documents using [CSS impact](../css/ad7-css-owned-invalidation-impact-classification.md).
Browser/runtime preserves independent dirty reasons in [page state](../../crates/browser/src/page/retained_render_state.rs).

| Change or failure | Required consequence |
| --- | --- |
| Only the supported underline changes | Recompute paint. Clean, compatible geometry can be reused after Layout reattaches current styles. A pending viewport or text change still requires layout. |
| Computed font inputs, line-height, wrapping, alignment, transform, or DOM text change | Recompute affected layout and downstream paint. Text directly affects geometry even when selector matching needs no update. |
| Unknown style impact, incompatible layout key or failed materialization | Conservatively relayout and rebuild dependent paint. Never paint stale fragments. |
| Future provider or measurement changes | Invalidate dependent geometry and paint when metrics can change. Invalidate affected paint even if only visual inputs change. The existing measurement generation reserves a key component. It does not implement font-change notifications. |

[AC6](ac6-retained-layout-artifact-foundation.md) keys owned layout data by
identity domain, layout inputs and style, viewport width, text measurement
and replaced metadata. [AC7](ac7-retained-paint-artifact-reuse-repaint-planning.md)
ties paint reuse to the layout key, paint style and inputs, clean state and
a runtime reuse decision. Keep frame borrows, temporary box IDs and backend
handles out of durable identities.

Bound work and allocation for untrusted text, validate source boundaries,
respect clusters when segmenting supported scripts and keep geometry finite.
At narrow widths, consume content, advance the line or terminate explicitly.
Avoid retrying the same unfit content on successive empty lines. Distinguish
unsupported behavior and exhausted limits from successful measurement.

Today [CSS discovery](../../crates/css/src/resource_references.rs) recognizes
explicit URLs in `@font-face` under the [AH8 restrictions](../platform/ah8-css-resource-reference-discovery.md).
[Browser](../../crates/browser/src/page/css_resources.rs)
blocks that context before URL resolution and [Fetch](../../crates/net/src/request.rs)
admits no font execution route. A future loader using the
[AI1 response contract](../platform/ai1-fetch-http-networking-response-contract.md)
must distinguish cancellation and resource failure from a missing local
face, discard stale completions and coordinate changes in availability with
runtime invalidation.

### Diagnostics

Given the same document, computed styles, font environment, resource state
and layout constraints, record decisions in stable source, line and paint order.
Text/Fonts explains selection, fallback, segmentation, metrics and candidate
breaks. Layout explains whitespace, chosen breaks, baselines, alignment and
decoration propagation. Paint explains ordered operations. Browser/runtime
correlates these with work and reuse decisions. Keep addresses, platform
handles and timing out of semantic snapshots. These are internal regression
contracts with no authority over rendering.

## Exclusions and extension points

- AM defers full Unicode shaping, complete OpenType shaping, full font
  fallback, variable fonts and color fonts. Extend CSS values and the
  Text/Fonts provider and shaping model for these features. Carry any new
  visual data through positioned fragments to Paint. Web font loading also
  requires the future resource lifecycle and runtime invalidation.
- Full bidi, vertical writing modes, ruby, MathML text layout and complete
  international typography remain outside AM. Extend text analysis and
  Layout's inline constraints, run ordering and fragment placement together.
- Editing, selection, IME and accessibility text navigation require separate
  input and accessibility contracts for mapping between source text and
  visual positions. Existing control-specific ranges establish no general
  editing model.

## Evidence and guardrails

Reject changes that let Layout or Paint parse CSS declarations, select
cascade winners, invent defaults, implement inheritance or maintain a second
property-impact table. Reject Paint-side wrapping, independent fallback
policy and network calls from typography consumers. Check each extension
against evidence at the owning boundary.

| Review question | Existing evidence |
| --- | --- |
| Does CSS distinguish inherited size, rejected decoration values and paint-only impact? | [Computed document tests](../../crates/css/src/computed/tests/document.rs), [specified-value tests](../../crates/css/src/specified/tests.rs) and [invalidation snapshot](../../crates/css/tests/fixtures/properties/invalidation_classification.snap). |
| Does Layout preserve propagation, line metrics and whitespace boundaries? | [Inline tests](../../crates/layout/src/inline/tests.rs) cover active underline, strut baseline, space measurement, block boundaries and textarea ranges. |
| Does Paint consume the placement in the documented order? | [Primitive tests](../../crates/gfx/src/paint/primitives.rs), lines 2215–2254, assert text before decoration and the underline rectangle using a fixed measurer. Adjacent tests cover omission and propagation through a span computing `none`. [Operation snapshots](../../crates/gfx/src/paint/debug.rs) expose semantic output. |
| Can runtime reuse geometry safely? | [Phase contracts](../../crates/browser/src/rendering/tests/contracts.rs), [text invalidation](../../crates/browser/src/rendering/tests/invalidation.rs) and [retained state tests](../../crates/browser/src/rendering/tests/runtime_state.rs) distinguish direct layout work from paint-only changes. |

The [AG5 projections](../conformance/ag5-phase-comparison-projections.md)
cover selected computed values including absolute font size, limited block
geometry and a guarded canvas sample. [Projection tests](../../crates/conformance/src/projection/tests.rs)
currently exclude line-height from the comparison projection. The [AG8 suites](../conformance/ag8-deterministic-reporting-and-suites.md)
cannot establish wrapping, shaping or glyph rendering parity. Broader claims
require dedicated deterministic fixtures and observations.
