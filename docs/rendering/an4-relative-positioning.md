# AN4 relative positioning (#1175)

CSS supplies computed `position` and physical insets, including the expanded
`inset` shorthand. Layout sizes the box and its descendants in their normal
formatting contexts. After flow layout, Layout resolves relative insets and
projects the visual position of the box and its descendants. Siblings, line
fitting, margin collapse, flex sizing and the document flow extent use the
original placements. See [CSS Positioned Layout Level 3 §§2, 3.1 and 3.3](https://www.w3.org/TR/2025/WD-css-position-3-20251007/#rel-pos).

## Supported offsets

| Insets on one axis | Used displacement |
| --- | --- |
| Both `auto` | Zero |
| Only `left` or `top` resolves | The resolved value, including zero and negative lengths |
| Only `right` or `bottom` resolves | The negation of the resolved value |
| Both resolve | `left` or `top` takes precedence in horizontal LTR flow |

Percentages use the [AN3 containing block](an3-containing-block-resolution.md).
Left and right use the content width. Top and bottom use the definite height
basis exposed by Layout, including the initial viewport height when supplied.
An inset percentage with an indefinite basis behaves as `auto` before
opposing sides are resolved. Auto-height containers and the existing flex
percentage-height restrictions can leave the block-axis basis indefinite.
CSS owns supported syntax and logical inset deferrals. See
[AN2 computed placement inputs](../css/an2-placement-property-inputs.md).

## Geometry and evidence

`LayoutBox::flow_border_box` and the normal-flow block geometry query expose
the original placement. `LayoutBox::border_box` exposes the visual border
rectangle. Content and padding edges reported by AN3 stay in pre-offset
space. Relative placement composes ancestor and local offsets before
projecting the visual origin. An atomic inline subtree uses its own prelayout
coordinates until its host line places the fragment, which carries the
enclosing translation into Paint.

Paint consumes visual border rectangles, inline fragments generated from the
visual content origin, and the moved overflow clips. The existing AB3/AB4
stacking and integer `z-index` rules use the relative positioning role.
Retained Layout preserves the two geometries on materialization, with the
existing CSS invalidation impacts for changes to `position` and insets.
Pointer hit testing uses the visual rectangles within its current
ancestor-bounds and hit-order model.

`to_relative_positioning_debug_snapshot` is internal regression evidence.
It lists relative boxes in generated order with the flow rectangle, resolved
local offset and visual rectangle. An unavailable offset marks a deferred
box or a box without supported relative placement. Atomic descendants'
rectangles in this snapshot use their prelayout coordinate space.

## Current limits

The supported subset covers in-flow block boxes and flex items with used
geometry. Relative offsets on ordinary inline boxes, line-placed inline-blocks
and inline replaced boxes are deferred. Their fragments still follow a
shifted block host, and supported block descendants inside a line-placed
inline-block can have offsets of their own. Logical insets, RTL and vertical
writing-mode conflict rules, and recomputing scrollable overflow from shifted
geometry remain deferred. [AN5](an5-absolute-positioning.md) covers absolute
placement. [AN6](an6-fixed-sticky-positioning.md) covers fixed placement and
the static sticky model. Float placement is follow-on AN work.
