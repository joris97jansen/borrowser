# AO11 advanced layout paint

[AO11](https://github.com/joris97jansen/borrowser/issues/1192) connects the
final geometry from [Flexbox](ao4-flex-sizing-and-alignment.md),
[Grid](ao6-grid-sizing.md), [Tables](ao8-table-layout.md) and
[Multi-Column](ao9-multi-column-layout.md) to the existing Paint phase.

## Paint handoff and order

Layout preserves generated children and box IDs in source order. It also
supplies the order-modified traversal for Flex and Grid items when it differs
from source order. Equal orders use source order, including for row and column
reversals. Reversal and Grid placement change coordinates. Anonymous text
items and out-of-flow children use the initial order in this traversal.
Out-of-flow boxes keep the existing positioned layout and stacking behavior.

Paint uses the order-modified traversal in the source subtree and for
equal-`z-index` stacking ties. An integer `z-index` on a static Flex or
Grid item establishes a context under the existing
[AB4 slots](ab4-stacking-context-paint-order.md). Its descendants share that
context, with their own contexts where applicable. Negative child contexts
paint above the context source box's background and border. When Grid wraps
a positioned control, its principal box provides the context.
Paint draws item
decorations, text and images using the final boxes and line fragments.
Existing overflow clips also apply when a descendant paints through a
separate stacking slot.

The table grid paints the table's background and border at the grid
rectangle. Captions and cells paint their own boxes and contents. In the
separated-border subset, the generated subtree paints its parent before
its row group, row and cell descendants, using the existing box decoration
and overflow rules. Layout supplies the caption side, table part roles and
used rectangles. Column and column-group backgrounds and full overlapping
table layer order remain deferred, as do collapsed borders and `empty-cells`.

Multi-Column block and line placements use the same paint path as other
placed fragments. Layout projects each rule rectangle between populated
columns from its final gap geometry and the current computed rule. Paint
fills visible solid rules above the container background and border,
inside its contents clip and before column content. No rule paints for a
single populated column, a zero width or height, or a transparent color.
Non-solid rule rasterization, scrollable column rules, complete CSS stacking
and paint order, and pointer traversal in order-modified order remain
deferred.

CSS classifies order and placement changes for Layout and Paint. Used
column geometry can be reused after a paint-only rule style change. Paint
then derives the rule from the retained coordinates and current computed
appearance. Browser owns the retained artifact and repaint decision.

## Regression surfaces

The AG catalogue contains `layout/advanced-flex`, `layout/advanced-grid`,
`layout/advanced-table` and `layout/advanced-multicol`. Their shared AG
projection observes selected border boxes through accepted frames.
The Browser tests use the same HTML to assert Layout, paint input, paint
order, stacking and operation snapshots across fresh and retained Layout.
The runtime regression checks clip, rule geometry, paint-only invalidation
and reuse through immediate frames.

- [CSS Display Level 3 §3, order-modified document order](https://drafts.csswg.org/css-display-3/#order-property)
- [CSS Flexbox Level 1 §4.3, 14 October 2025 CRD](https://www.w3.org/TR/2025/CRD-css-flexbox-1-20251014/#painting)
- [CSS Grid Level 1 §6.5, 26 March 2025 CRD](https://www.w3.org/TR/2025/CRD-css-grid-1-20250326/#z-order)
- [CSS 2.2 Appendix E §E.2, stacking context painting order](https://www.w3.org/TR/CSS22/zindex.html#painting-order)
- [CSS 2.2 §17.5.1, table background layers](https://www.w3.org/TR/CSS22/tables.html#table-layers)
- [CSS Multi-Column Level 1 §5, 16 May 2024 CR Snapshot](https://www.w3.org/TR/2024/CR-css-multicol-1-20240516/#column-gaps-and-rules)
