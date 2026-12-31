# AM10 typography closeout

Milestone AM establishes horizontal left-to-right document typography for
static HTML and CSS. It connects computed typography to face matching and
measurement, processes text for line fitting, and hands positioned text and
decorations to Paint. The font inventory and the desktop adapter have
different coverage. The remaining work is tracked in the engine feature gaps.
[Milestone AM](https://github.com/joris97jansen/borrowser/milestone/99) ·
[AM1 ownership contract](am1-text-fonts-line-breaking-and-typography-contract.md) ·
[Typography gaps](../engine-feature-gap-tracker.md#am10-typography-closeout-1171)

## From computed CSS to positioned text

- CSS computes family lists, absolute sizes, numeric weights and style keywords.
  It also computes line height, whitespace, word break, overflow wrap,
  transform, horizontal and vertical alignment, and the decoration longhands.
  Unitless line height inherits as a multiplier. Percentages compute to a
  length against the declaring element's font size. Typography that changes
  geometry invalidates Layout and Paint. Decoration-only changes can refresh
  Paint from retained geometry and current styles. [Computed properties](../css/am2-typography-property-foundation.md) ·
  [Decoration properties](am9-text-decoration.md#css-values)
- Text/Fonts takes a caller-owned static inventory. It tries named families
  and configured generics in CSS order, matches style before weight within
  the first usable family, and tries the provider's default sans-serif family
  after exhaustion. The portable measurer scales OpenType metrics and scalar
  advances from the selected face. Missing glyph advance uses glyph zero when
  available, with deterministic synthetic advances and metrics for unavailable
  data. The desktop currently measures and draws strings with egui and uses
  synthetic baseline metrics. [Font selection](am3-font-selection-contract.md) ·
  [Metrics and measurement](am4-font-measurement-contract.md)
- Layout collects source-associated items and normalizes whitespace and case
  before measurement. Collapsing can span ordinary inline boundaries. The
  preserved modes keep spaces, segment breaks or both according to their CSS
  policy. Uppercase and lowercase use unconditional Unicode mappings, with
  original UTF-8 byte ranges retained even when output length changes. Each
  processed text span becomes a logical shaping input. The static backend
  supports ASCII and NBSP scalar mapping and reports other input as deferred
  Unicode shaping, independently of glyph coverage. [Run boundary](am5-text-run-and-shaping-contract.md) ·
  [Whitespace and case mapping](am6-whitespace-and-text-transform.md)
- Text supplies default Unicode opportunities and extended grapheme boundaries.
  Layout applies computed wrapping policy and chooses line endings against
  measured advances. Ordinary opportunities take precedence over emergency
  wrapping. An oversized word can overflow intact under normal wrapping.
  `break-all` adds alphanumeric opportunities, `keep-all` suppresses a subset
  of them, and `overflow-wrap` supplies grapheme-safe emergency boundaries
  under the supported values. `anywhere` contributes those boundaries to
  min-content. `break-word` on `overflow-wrap` leaves min-content based on
  ordinary opportunities. The default algorithm uses Unicode 15.0 and
  emergency grapheme boundaries use Unicode 16.0.
  [Wrapping policy](am7-line-breaking.md) ·
  [UAX #14 rev. 49 §6](https://www.unicode.org/reports/tr14/tr14-49.html#Algorithm) ·
  [UAX #29 rev. 45 §3](https://www.unicode.org/reports/tr29/tr29-45.html#Grapheme_Cluster_Boundaries)
- Layout fits the host strut, text and atomic inlines into each line using
  the active measurer's ascent and descent, signed half-leading and a shared
  baseline. Replaced elements can align their bottom margin edge to the
  baseline or use top or bottom line edges. Horizontal start/left, end/right
  and center offset the fitted line. Justify uses start alignment and leaves
  spacing intact. [Line metrics and alignment](am8-inline-alignment.md) ·
  [CSS 2.1 §10.8](https://www.w3.org/TR/2011/REC-CSS2-20110607/visudet.html#line-height) ·
  [CSS Text 3 §6.1, August 2026](https://www.w3.org/TR/2026/CRD-css-text-3-20260814/#text-align-property)

## Layout and Paint handoff

The line engine gives each fragment a position, baseline, advance and paint
rectangle. Decoration origins carry their own color, line type, thickness
and baseline-relative offset through ordinary inline descendants. A child
with `none` adds no origin and still carries its ancestor's strokes. An
atomic inline interrupts the span. Layout derives strokes from the final
text advance and keeps origins through wrapping. Paint uses the positioned
text and decoration metadata for clipping, stacking and drawing. It paints
underline and overline before the text and line-through after it, with a
bounded stroke budget. Browser owns invalidation and retained artifacts.
Paint can replay Layout's projection against retained geometry when
current computed styles change a decoration.
[AM9 geometry and ordering](am9-text-decoration.md#layout-propagation-and-metrics) ·
[Retained rendering](ac10-retained-rendering-runtime-closeout.md)

## AG fixtures and regression snapshots

The AG catalogue discovers the four engine-authored `typography/` fixtures.
Its shared phase projection checks authored expectations on an accepted
production Browser frame. The internal snapshots exercise the same HTML
inputs with the relevant font or rendering adapter. They pin engine
decisions and semantic paint operations. The AG comparisons are limited to
the selected shared fields. The block-height expectations include Borrowser's
existing 4 CSS px line inset at each end of the block axis. They record local
geometry, which can differ from another engine. [Inline line construction](w7-inline-formatting-context-foundations.md#line-construction) · [AG phase projection](../conformance/ag5-phase-comparison-projections.md)

| Fixture | AG projection | Internal snapshot |
| --- | --- | --- |
| [`typography/font-selection`](../../crates/conformance/fixtures/typography/font-selection.fixture.json) | Computed font sizes and block heights with explicit line height. | Named family, later generic, style and weight substitution, default fallback, OpenType and synthetic metrics, and mapped, zero and missing glyph advances from the portable inventory. |
| [`typography/whitespace`](../../crates/conformance/fixtures/typography/whitespace.fixture.json) | Block heights for normal, pre, pre-wrap and pre-line. | Source and processed spans, collapsed and preserved spaces, forced breaks, expansion of ß under uppercase, a deferred combining-mark run, and run and break boundaries. |
| [`typography/wrapping`](../../crates/conformance/fixtures/typography/wrapping.fixture.json) | Block heights for ordinary punctuation wrapping, an overwide word under normal wrapping, emergency wrapping and break-all. | Candidate and selected boundaries distinguish ordinary, emergency and suppressed wrapping. |
| [`typography/alignment-decoration`](../../crates/conformance/fixtures/typography/alignment-decoration.fixture.json) | Computed font sizes and host block heights for length and unitless line heights. | Struts, line boxes, baselines, horizontal alignment offsets, baseline/top/bottom placement for inline images, independent decoration origins and ordered text/decorations in Paint. |

Run one fixture with `cargo run -p borrowser-conformance --locked -- typography/wrapping`.
Run the focused snapshots with
`cargo test -p borrowser-conformance -p text --locked am10_`.
The font fixture uses the existing engine-authored OpenType test data.
Layout and Paint snapshots use egui's bundled fonts at a fixed scale. These
are internal regression contracts. A cross-engine match applies only to
requested shared observations, and a semantic Paint snapshot provides
operation evidence without making a pixel claim.
[AG commands](../../crates/conformance/README.md#am10-typography-fixtures)

## Deferred work and extension points

- **AQ responsive rendering** can reevaluate CSS media conditions and
  viewport-dependent typography inputs, then invalidate affected Layout and
  Paint when the environment changes. [AQ rendering environment](aq2-rendering-environment.md)
- **AP paint fidelity** can extend Paint's fragment input to resolved faces
  and positioned glyph clusters, with richer decoration stroke shapes,
  glyph-ink-aware placement and skip-ink. [AP milestone](https://github.com/joris97jansen/borrowser/milestone/102)
- **AN positioning and future writing modes** can carry logical line axes and
  source-associated fragments through float bands, positioned contexts and
  page fragmentation. Layout continues to own fitting and placement.
  [AN positioning and fragmentation](an10-positioning-floats-fragmentation-closeout.md)
- **Web fonts** can deliver validated, eligible face data through the font
  provider. Browser needs an inventory generation for affected measurements
  and a relayout path when face availability changes. Host discovery, full
  glyph fallback, variable and color fonts also remain deferred.
  [AM3 provider contract](am3-font-selection-contract.md#inventory-and-matching)
- **International typography** can extend the shaping boundary with script and
  direction itemization, cluster mappings and a full OpenType shaper.
  HarfBuzz integration, bidi, vertical writing, ruby, advanced Unicode and
  language-specific breaking, dictionary segmentation, hyphenation and full
  justification remain open. Full CSS text-decoration compatibility also
  remains open. [AM5 shaping boundary](am5-text-run-and-shaping-contract.md) ·
  [AM7 line breaking](am7-line-breaking.md)
- **Selection, editing and accessibility** can build on source spans and
  positioned fragments with future cluster and caret mappings. Document
  selection, editing and contenteditable, IME for document editing, and
  accessibility text navigation require their own contracts.
  [Typography gaps](../engine-feature-gap-tracker.md#am10-typography-closeout-1171)
