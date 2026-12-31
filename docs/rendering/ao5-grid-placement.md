# AO5 Grid formatting and item placement

[AO5](https://github.com/joris97jansen/borrowser/issues/1186) implements Grid
participation and logical placement under the
[AO formatting-system contract](ao1-advanced-layout-formatting-system-contracts.md).
Layout reads the typed computed longhands documented in
[AO2](../css/ao2-advanced-layout-properties.md), including the numeric values
from `grid-row`, `grid-column` and `grid-area`.

## Generated boxes and track definitions

A block grid participates in block flow. An inline grid is atomic in its
parent's inline context. Both establish an independent Grid context. Direct
generated in-flow elements become items with block outer roles. An anonymous
outer box can host an inline-only native control while keeping its computed
item inputs. Direct
generated text sequences form anonymous block items with the container's
inherited typography and the initial item placement and order. Whitespace-only
sequences generate no item. Absolute and fixed children stay in the generated
tree and take the common positioning path. Floats on direct grid items have
no effect on participation.

Each axis holds the expanded explicit template, the `grid-auto-*` track
pattern and its computed gap. The `grid-template-areas` matrix can extend
the explicit axis. Tracks beyond the corresponding template list start with
the `grid-auto-*` pattern. Lengths, percentages, fractions and track sizing
functions retain their computed types for sizing. Track coordinates are
logical and half-open, with line 0 at the start of the explicit grid.
Implicit tracks can precede line 0 or follow the explicit extent.

## Placement

Layout visits items in computed `order` and generated child order for ties.
Signed numeric lines resolve against the explicit grid, and numeric spans
can be anchored at either edge. Reversed pairs are sorted and equal edges
resolve to one track. Fully definite items reserve their cells first and
can overlap one another. Sparse auto-placement first handles items locked
to the flow axis, then fixes the cross-axis extent and places the remaining
items with a forward cursor. Column flow swaps the two logical axes.
Occupancy covers an item's entire span. Generated child order is preserved.

The placement coordinate range is −10,000 through 10,000 on each axis.
Definite areas crossing the limit are clipped and areas entirely outside it
use the terminal track on that side. Once auto-placement exhausts the
available tracks, it uses the terminal track on its search axis. Occupancy
shares each bitset across adjacent major tracks and skips occupied runs.
Layout discards occupancy after placement.

## Snapshot and remaining scope

The internal `to_grid_debug_snapshot` records track definitions, implicit
track counts, gap inputs, generated item identities, logical ranges and
placement phases. Retained Layout stores the immutable placement result
using child indices local to each container.

Named line definitions and named line and area resolution are deferred.
Named line references fall back to auto, and a named span falls back to one
track. A requested `dense` flow uses sparse placement on the requested axis.
Item generation for `display: contents` and generated pseudo-elements follows
the engine's current box generation limits.

[AO6](https://github.com/joris97jansen/borrowser/issues/1187) covers track
sizes, intrinsic contributions, gap resolution, alignment and final item
rectangles. The current paint handoff uses normal-flow geometry.
Grid-area containing blocks for positioned children and order-modified
painting are part of the later AO integration work.

## Specification

[CSS Grid Layout Level 1, §§5.1, 5.4, 6, 7.1, 7.6 and 8.3–8.5](https://www.w3.org/TR/2025/CRD-css-grid-1-20250326/#grid-containers)
