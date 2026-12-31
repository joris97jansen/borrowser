# AO3 flex formatting inputs

[AO3](https://github.com/joris97jansen/borrowser/issues/1184) extends the
[AO formatting-system contract](ao1-advanced-layout-formatting-system-contracts.md)
and the [Milestone Z row layout](z8-flex-layout-invariants-extension-points.md).
CSS supplies the computed longhands, including the expansion of `flex-flow`,
`flex` and `gap`. See [AO2](../css/ao2-advanced-layout-properties.md).

## Generated participation

A generated flex container establishes an independent Flex formatting
context. A block flex container participates in its parent's block flow.
An inline flex container is an atomic box in its parent's inline context.
Its own children use the Flex context. CSS blockification can give authored
`inline-flex` a block outer role, including on the document element and on
nested flex items.

Direct generated in-flow children become items. A nested flex container
can participate as an item and establish a separate context for its own
children. Absolute and fixed children stay in the generated tree and use
the existing positioning path. Floats on direct flex items do not change
membership. A generated element box ends a text sequence. Contiguous
generated text gets an anonymous block item with inherited typography
and initial non-inherited item values. Sequences made entirely of document
whitespace generate no item. In other sequences, inline layout applies
[AM6 whitespace and case processing](am6-whitespace-and-text-transform.md).
The wrapper anchors to the container and each text child keeps its original
source identity.

## Collection and gaps

The input list sorts by increasing computed `order` and then by index in
the original generated child list. Generated tree order and source
association stay intact. The direction and wrap inputs record all four
directions and all three wrap modes. A reverse direction changes axis
orientation for placement. It does not reverse the order-modified list.
The item inputs carry typed grow, shrink, basis, and the available
`min-width` and `max-width` constraints.

For row directions, the item gap is `column-gap` and the line gap is
`row-gap`. Column directions swap those roles. The current row geometry
uses the item gap in its free-space budget and between adjacent items,
with no leading or trailing gutter. `normal` has a used value of zero.
Row percentages use a definite content-box inline size, with a zero
gap for cyclic percentages. The snapshot reports both authored gaps
and the used item gap of the row pass. An auto-width inline flex box
measures the current single row from the same collected items, their
size constraints and the definite gutters. The resulting atomic box has
a used width and height in its parent line.

## Remaining scope

[AO4](https://github.com/joris97jansen/borrowser/issues/1185) owns column and
reverse placement, line formation, between-line gaps, authored flex
basis and factors, alignment, baselines, and flex-specific intrinsic
sizing across directions and wrap modes. Until then, directions and
wrap modes use the existing single-row geometry. Column directions
suppress the main-axis gutter in that fallback. Replaced elements use
existing box and intrinsic sizing behavior. This issue does not add
box generation for `display: contents`, generated pseudo-elements, or
unsupported element namespaces. Flex-specific static positioning and
order-modified painting are tracked in the AO integration issues.

Layout's version 2 flex snapshot records generated sources, order-modified
membership, computed inputs and the used row geometry side by side.
Fresh and compatible retained Layout use the same collection from
generated relationships and computed style.

## Specifications

- [CSS Flexbox Level 1 §§3–5, 7 and 9](https://www.w3.org/TR/2025/CRD-css-flexbox-1-20251014/#flex-containers)
- [CSS Display Level 3 §§1–3](https://www.w3.org/TR/2026/CRD-css-display-3-20260605/#intro)
- [CSS Box Alignment Level 3 §§8.1–8.3](https://www.w3.org/TR/2025/WD-css-align-3-20250311/#gaps)
