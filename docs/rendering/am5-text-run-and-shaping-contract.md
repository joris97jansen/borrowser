# AM5 Text runs and shaping

[AM5](https://github.com/joris97jansen/borrowser/issues/1166) adds typed runs
between [computed typography](../css/am2-typography-property-foundation.md),
[font measurement](am4-font-measurement-contract.md), and Layout's inline
formatting. CSS remains the authority for computed style. Text/Fonts owns
shaping policy and measurement. Layout owns source identity, whitespace
across boxes, break selection and placement. Paint consumes placed fragments.

## Run boundaries

- Layout's inline items keep each text node and its computed style separate.
  They retain the existing collapsible-space boundaries and box order. A
  replaced or atomic inline occupies its own item. Text in an inline-block
  is collected in that box's formatting context.
- A `TextRun` receives the processed slice and its computed style. The layout
  item independently stores the original text node and half-open UTF-8 byte
  span. A collapsed space maps to the first contributing separator, which also
  supplies its style. This mapping lives at collection, before width-dependent
  trimming and line placement.
- `text-transform: none` preserves the input. The other computed values are
  recorded as deferred. [AM6](https://github.com/joris97jansen/borrowser/issues/1167)
  will supply transformed text before measurement, with source spans kept
  independently of output length. The case mapping and processing order are
  specified in [CSS Text Level 3 §2, 30 September 2024](https://www.w3.org/TR/2024/CRD-css-text-3-20240930/#transforming).
- Each span goes to the current backend as one logical `ShapingRun`. Shaping
  boundaries do not introduce new line breaks. Existing document line fitting
  and intrinsic sizing still group text across inline style boundaries when
  no break opportunity intervenes. Textarea wrapping, control sizing and caret
  measurement use the existing string measurement interface. Contextual
  shaping across eligible inline boundaries is future work under [CSS Text Level 3 §7.3](https://www.w3.org/TR/2024/CRD-css-text-3-20240930/#boundary-shaping).

## Measurement and paint

`ScalarMapping` covers ASCII and U+00A0. A span containing any other scalar is
classified as `DeferredUnicode`. This is a conservative support boundary.
It defers script and direction itemization, contextual forms, ligatures,
normalization, mark positioning, emoji sequences and variation selectors.
The static backend measures deferred input in logical scalar order using the
same advances as simple input. It leaves the original sequence together in
the paint text, so Arabic, combining marks and emoji sequences carry through
without a new split inside the span. The fallback can give inaccurate widths
or glyph placement for such text. Later shaping must preserve cluster and
source mappings, as described in [Unicode 16.0 UAX #29 §3](https://www.unicode.org/reports/tr29/tr29-45.html#Grapheme_Cluster_Boundaries).

The static provider's `MeasuredRun` records the selected face, shaping mode,
advance, metrics and glyph coverage. Missing mappings use the selected face's
`.notdef` advance or the existing synthetic fallback. A missing advance table
uses synthetic widths without changing coverage. Coverage is unknown when
face data is unavailable. These rules build on the [AM4 fallback contract](am4-font-measurement-contract.md#advance-measurement)
and [OpenType 1.9.1 `cmap`](https://learn.microsoft.com/en-us/typography/opentype/spec/cmap).

The paint handoff uses the existing positioned `InlineFragment::Text` and
`PaintText`. The desktop backend still measures and draws strings with egui.
Passing a static provider supplies font-specific advances to Layout. Drawing
those exact glyph IDs and outlines through Paint requires a future handoff
with the resolved face and positioned glyph clusters. AM5 records support
and coverage without claiming that the desktop uses the static inventory.

`to_inline_items_debug_snapshot` v2 records item order, source identity and
UTF-8 offsets, font size, transform status, and shaping mode without storing
document text. `text_measurement_debug_snapshot` records the font decision,
advance sources and missing or unknown coverage for an individual span. Both
are internal regression contracts.
