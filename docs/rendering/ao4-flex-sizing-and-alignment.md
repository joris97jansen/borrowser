# AO4 flex sizing and alignment

[AO4](https://github.com/joris97jansen/borrowser/issues/1185) implements the
static flex sizing and placement pass that follows
[AO3 item collection](ao3-flex-formatting-inputs.md). Layout consumes typed
computed style, the generated item sequence, ordinary sizing inputs and
intrinsic contributions from the text and replaced sizing paths. Layout
places the resulting border boxes, and Paint consumes their geometry.

## Sizing and placement

1. Map the row or column main axis and the cross axis to physical axes in the
   supported horizontal left-to-right writing mode. Reversed axes reverse the
   origin and the corresponding margin sides. Items remain in order-modified
   sequence for line construction.
2. Resolve a content-box flex base from a length, a percentage of a definite
   main size, or the preferred main size for `auto`. An automatic or
   indefinite basis can draw on measured content. Inline-axis content
   measurement uses text intrinsic widths and image sizing. Column content
   measurement uses a preliminary block layout at the item's provisional
   width. A stretched single-line item can use its definite cross size
   during measurement, including for aspect-ratio transfer into the basis.
3. Collect lines using outer hypothetical sizes, which include main-axis
   min/max constraints, padding, borders and margins. Count gaps only between
   items. Rows wrap against the used inline size. Columns wrap against a
   definite block size and size to their content in the automatic block axis.
4. Choose growth or shrinkage per line, freeze inflexible items and
   redistribute when constraints limit a target. Shrink weights multiply the
   shrink factor by the inner flex base. Fractional factors below a combined
   factor of one can leave free space. Pack the resulting items with
   `justify-content` after accounting for used sizes and gaps.
5. Measure each item's cross size with its flexed main size. A single-line
   container uses its used cross extent for the line. In a wrapping
   container, `align-content` packs or stretches the measured lines with
   the line gaps. Cross-axis placement resolves `align-self` against
   `align-items`; stretch applies to automatic cross sizes and respects
   supported sizing constraints. A stretched item can relayout its contents
   in its new cross size. Positions and sizes written to the Layout tree
   are physical border-box geometry.

Length gaps resolve directly. Percentage bases and percentage gaps use
definite content-box sizes on the relevant axis. Cyclic gap percentages use
zero, and an indefinite percentage flex basis falls back to content.
Row `min-content`, `max-content` and `fit-content` bases use the existing
inline intrinsic and shrink-to-fit inputs. Inline intrinsic container
contributions sum a row's items and gutters, use the widest item for a
wrapping row's minimum, and use the widest cross contribution for columns.

The version 3 internal flex snapshot records order-modified item inputs,
base and used sizes, axis offsets, resolved alignment and final rectangles.
Per-line records give the item index range, outer base total, initial and
remaining free space, distribution, cross size and physical cross offset.
The same records survive retained Layout materialization.

## Remaining scope

Baseline alignment uses positional fallbacks. Content-based automatic
minimums, flex auto-margin distribution, full intrinsic sizing (including
the maximum cross contribution of a wrapped column and distinct intrinsic
block-axis keywords), and full flex percentage definiteness propagation
remain open. The CSS sizing subset supports author min/max widths, with
min/max heights pending. Flex-specific positioned static anchors,
fragmentation and additional writing modes remain in the
[feature tracker](../engine-feature-gap-tracker.md).
[AO11](ao11-advanced-layout-paint.md) covers order-modified painting.

- [CSS Flexbox Level 1, §§7–9](https://www.w3.org/TR/2025/CRD-css-flexbox-1-20251014/#flexibility)
- [CSS Box Alignment Level 3, §§4–6 and 8](https://www.w3.org/TR/2026/WD-css-align-3-20261008/#alignment-values)
