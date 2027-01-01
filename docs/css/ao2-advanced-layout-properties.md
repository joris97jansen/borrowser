# AO2 advanced layout CSS inputs

CSS owns the cascade, value validation, computed defaults and invalidation
metadata for the advanced layout longhands. Layout reads `ComputedStyle::get`
and matches the typed `ComputedValue::AdvancedLayout` payload. Absolute lengths
are CSS pixels. Percentages, `fr`, alignment keywords, `normal` gaps and
intrinsic sizing keywords retain their distinct meanings until used-value
resolution. The property registry exposes the accepted value shape, initial
value, inheritance and invalidation classification.

| Area | CSS support |
| --- | --- |
| Display | `flex`, `inline-flex`, `grid`, `inline-grid`, `table`, `inline-table`, and the eight table-internal keywords. The equivalent `block` or `inline` plus `flex`, `grid` or `table` pairs map to the same typed values. [AO3](../rendering/ao3-flex-formatting-inputs.md) and [AO5](../rendering/ao5-grid-placement.md) establish Flex and Grid contexts for the corresponding variants. [AO7](../rendering/ao7-table-formatting-tree.md) generates table formatting boxes from computed table roles. CSS blockifies the advanced inline and table-internal displays before inheritance and Layout when the element is the document root, is absolutely positioned or floated, or is a child of a Flexbox or Grid container. Existing replaced-element handling applies. |
| Flexbox | All four directions, the three wrap modes, signed `order`, finite nonnegative grow and shrink factors, and `flex-basis` from `auto`, `content`, `min-content`, `max-content`, `fit-content` or a nonnegative length-percentage. The omitted basis in `flex` is the zero length per Flexbox §7.1. `flex: none` is `0 0 auto`. |
| Alignment and gaps | `justify-content`, `align-content`, `align-items` and `align-self` accept their positional, baseline, distribution and overflow-alignment keywords where the respective grammar permits them. `gap` expands to row and column gaps. Both accept `normal` and nonnegative length-percentages. The three historical Grid gap names enter the same canonical cascade. |
| Grid | Explicit and automatic track lists support nonnegative lengths, percentages, fractions, `auto`, intrinsic sizes, `minmax()` and `fit-content()`. Explicit lists also support positive integer `repeat()`. CSS preserves each repeat pattern and caps the expanded list at 1,024 tracks. Auto-flow accepts both axes with optional `dense`. Grid placement supports `auto`, signed nonzero 32-bit line indices, positive spans and case-sensitive names. `grid-template-areas` validates rectangular named areas, stores zero-based ranges with exclusive ends and caps the area matrix at 4,096 cells. |
| Tables | `table-layout` accepts `auto` and `fixed`. `border-collapse`, `border-spacing`, `caption-side` and `empty-cells` inherit. Spacing accepts one or two absolute lengths in horizontal, vertical order after computation. |
| Multi-Column | `column-count`, `column-width`, `columns`, `column-fill` and the column rule longhands and shorthand. Rule widths resolve keywords to CSS pixels and compute to zero with style `none` or `hidden`. `currentcolor` stays typed until the used rule color is needed. The AN `break-before`, `break-after` and `break-inside` longhands supply the shared fragmentation inputs. |

The supported length units are `px`, unitless zero, `vw`, `vh`, `vmin`
and `vmax`. Viewport lengths follow existing CSS admission and basis rules,
including atomic rejection of shorthands when the basis is unavailable.
Viewport traces record the first viewport length of a compound value.
The computed style snapshot contains the entire value. Shorthands expand
atomically. Omitted values reset to the longhand defaults except where the
shorthand defines its own defaults or Grid placement copies a named line.

CSS classifies sizing, placement and alignment changes as Layout-affecting.
Track sizing, gaps, flex factors and table sizing inputs can also affect
intrinsic sizes. Column controls and AN break controls can affect
fragmentation. `order` can affect paint order. Column rule appearance affects paint.
Collapsing borders, border spacing and empty-cell handling can affect
geometry as well as paint. Empty-cell handling follows the CSS 2.2 model
for invalidation, including its zero-height rule for fully hidden rows.

Grid line-name definitions in brackets, automatic or nested repeats,
subgrid, masonry, `grid` and `grid-template` shorthands, and Grid's separate
`justify-items` and `justify-self` alignment inputs remain deferred. Length
math, relative font units, functional flex basis sizing and color functions
remain outside the supported value subset. Column rule widths retain
subpixel CSS lengths until device-pixel painting is implemented. Flexbox
sizing and alignment, Grid placement and sizing, table wrappers and
anonymous boxes, and Multi-Column geometry and fragmentation are covered
by separate AO issues.

## Specifications

- [CSS Display Level 3 §§2–2.7](https://www.w3.org/TR/2026/CRD-css-display-3-20260605/#the-display-properties)
- [CSS Flexbox Level 1 §§5–8](https://www.w3.org/TR/2025/CRD-css-flexbox-1-20251014/#flow-order)
- [CSS Box Alignment Level 3 §§5–8](https://www.w3.org/TR/2026/WD-css-align-3-20261008/#content-distribution)
- [CSS Grid Level 1 §§7–8](https://www.w3.org/TR/2025/CRD-css-grid-1-20250326/#grid-definition)
- [CSS 2.2 §§17.2–17.6](https://www.w3.org/TR/CSS22/tables.html)
- [CSS Multi-Column Level 1 §§3–5, 7](https://www.w3.org/TR/2024/CR-css-multicol-1-20240516/#the-number-and-width-of-columns)


[AO6](../rendering/ao6-grid-sizing.md) adds typed `justify-items` and
`justify-self` through the same item alignment value family. Their initial
values are `normal` and `auto` respectively. The supported inline positions
include `left` and `right`.
