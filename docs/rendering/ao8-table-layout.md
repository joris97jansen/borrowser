# AO8 table sizing and placement

[AO8](https://github.com/joris97jansen/borrowser/issues/1189) lays out the
[table formatting tree](ao7-table-formatting-tree.md) generated from computed
display. Layout assigns slots and sizes tracks before it projects column,
row group, row, cell and caption rectangles. The wrapper participates in the
parent flow with its own margins and includes the caption stacks. The grid
owns the table's width, height, padding, borders and background. Paint consumes
the resulting box, inline and overflow geometry through the existing pipeline.

## Slots

The first header group precedes body rows and the first footer group follows
them. Additional header and footer groups keep their relative source order
among body groups. Generated child order and source identity remain available
independently of the visual order.

Layout reads unqualified HTML `colspan`, `rowspan` and column `span` attributes
from the applicable element-backed boxes. It searches for an available run of
columns for each cell, including slots already occupied by cells from earlier
rows. Malformed overlap is recovered by advancing to the next free run.
`rowspan="0"` runs to the end of the current group. Positive row spans stop at
the last existing row of that group. A consecutive run of direct CSS rows
acts as a group for the span calculation. Anonymous cells and CSS table
roles on other elements default to a single slot.

Column spans are limited to 1,000 per attribute and row spans to 65,534.
Each table can allocate at most 4,096 columns. A cell extending past that
budget is truncated to the remaining slots. A cell with zero remaining slots
starts at the end of the grid's track geometry with no slot width. It still uses
ordinary content layout and overflow. Active occupancy uses one entry per
allocated column, without a row-by-column matrix.

## Width

The grid content width includes inter-column spacing and the spacing at each
outer edge. Table padding and borders surround this content box. Cell
contributions include their padding and borders and exclude margins. Column
hints are CSS width values, with an explicit column width taking precedence
over its group's fallback. An empty column group can declare implicit columns
with its HTML `span`.

- **Fixed.** A resolvable table `width` selects fixed layout when requested.
  Column and column-group hints take priority. A first-row width hint covers
  its cell's span, with any remaining contribution divided among unassigned
  columns after accounting for assigned widths and intervening spacing. Other
  rows may add unassigned columns to the grid. Unassigned tracks share the remaining width, or
  all tracks share any extra width when every track has a hint. Oversubscribed
  hints can expand the table.
- **Auto.** Each column has a minimum and a preferred width. The minimum uses
  the cell's min-content text or replaced-element contribution and any
  applicable width hint. The preferred width uses max-content. Both include
  the insets used by normal-flow inline layout. Multi-column
  cells add deficits after single-column cells, in order of increasing span,
  with deficits divided equally across the spanned columns. An auto-width
  table fits available space between the resulting minimum and preferred
  widths. Caption min-content contributes a floor. Definite widths and
  min/max-width constraints apply subject to the track and caption minimum.
  Width beyond the minimum first grows columns toward their preferred widths
  in proportion to their available growth. Further space divides equally.

A table wrapper participating as a Flex or Grid item supplies the grid's
content sizes and edges to the parent algorithm. The item sizing respects
the minimum width required by the table tracks. In column Flexbox the wrapper
measurement also includes captions.

Percentage width hints for cells and columns resolve against the track budget
of a definite-width table. Percentages that would depend on the result of
auto sizing have no contribution in the intrinsic pass. Fixed layout with
`width:auto` uses auto layout.

## Height, alignment and overflow

Cells lay out normal-flow text, blocks and replaced elements at the resolved
span width. Row height takes the maximum of the single-row cell requirements
and any absolute CSS row height. Absolute cell heights are minimums. A spanning
cell spreads any remaining height deficit across its covered rows. A definite
grid height can grow rows evenly. Vertical border spacing applies between
rows and at the grid edges, including around a span's start and end.

The existing first in-flow line baseline feeds baseline alignment for cells
starting in the same row. The content bottom supplies the fallback for a cell
without a baseline. The supported alignment values are baseline, top and
bottom. Captions form top and bottom stacks at the wrapper width and keep
source order within each stack. In fixed layout a wide caption can overflow
its available space. Wide fixed-layout content can also overflow a cell
without widening its tracks. The cell's existing overflow policy applies.

The internal table snapshot includes the chosen algorithm, spacing, column
minimums, preferred and used widths, visual rows and used heights, cell slot
ranges and rectangles, alignment offsets, and caption sides and rectangles.
Retained Layout materializes the same decisions. Browser invalidates the
table geometry and downstream Paint when a DOM publication changes a
slot-defining attribute, even if CSS can reuse its computed styles.

## Limits

Collapsed-border requests use separated geometry with the computed spacing.
Border conflict resolution, column background layers, and correct overlap
ordering of distinct table background layers are deferred. The subset also
leaves out `empty-cells` paint suppression, collapsed visibility, percentage
row and cell heights, row-group height constraints, auto margin alignment,
outer inline-table baseline rules, writing-mode-specific table algorithms,
table-specific positioned containing blocks and fragmentation. HTML
presentational hints and table-specific UA metrics remain deferred.

- [CSS 2.2 §§17.3–17.6, columns, wrapper, table sizing, and separated borders](https://www.w3.org/TR/CSS22/tables.html#columns)
- [CSS Flexible Box Layout Level 1 §4, tables as flex items](https://www.w3.org/TR/2025/CRD-css-flexbox-1-20251014/#flex-items)
- [HTML Living Standard §§4.9.11–4.9.12.1, span attributes and forming a table](https://html.spec.whatwg.org/multipage/tables.html#forming-a-table)
