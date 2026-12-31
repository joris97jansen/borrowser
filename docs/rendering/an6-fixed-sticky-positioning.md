# AN6 fixed and sticky positioning (#1177)

CSS supplies the computed positioning scheme and physical insets. Layout
owns placement. Paint draws the resulting geometry, and Browser supplies the
viewport dimensions when building a retained Layout artifact.

## Fixed boxes

Fixed boxes are removed from normal flow. They contribute neither to sibling
placement nor to the document flow extent. Layout uses the separate
[AN3 fixed viewport reference](an3-containing-block-resolution.md) at the
canvas origin, even inside another positioned box. Supported inline elements
and images blockify. A placed fixed box supplies its padding box as the
containing block for absolute descendants.

Fixed placement uses the [AN5 absolute sizing and placement rules](an5-absolute-positioning.md).
Lengths measure from viewport edges on axes with usable insets. Horizontal
percentages use the viewport width, and vertical percentages use its measured
height. When only the width is known, vertical percentages behave as auto.
A bottom inset alone needs a definite height. An axis without a usable inset
uses the corresponding static margin anchor from normal flow, including any
relative movement of that anchor. A supplied zero height is definite.
See [CSS Positioned Layout Level 3 §§2.1, 3.5 and 4](https://www.w3.org/TR/2025/WD-css-position-3-20251007/#def-cb).

## Sticky boxes

Sticky boxes remain in their normal formatting context and contribute to flow
sizing and sibling placement. The normal-flow containing block is still
available, and a supported sticky box can establish the containing block for
absolute descendants. The static renderer preserves the computed insets,
including percentages and auto, and applies zero local sticky displacement.
An ancestor's visual movement still applies.

Implementing sticky constraints requires a nearest scrollport, its geometry
and scroll position, and the normal-flow containing block that bounds
movement. Overflow clipping alone supplies none of the scroll state. The
static model defers scrollport selection, inset resolution against the
scrollport, and the resulting adjustment, including any adjustment an engine
with scrollports might make at zero scroll. See
[CSS Positioned Layout Level 3 §§3.1 and 3.4](https://www.w3.org/TR/2025/WD-css-position-3-20251007/#sticky-pos).

## Paint, retention, and supported boundaries

Paint consumes visual boxes, including box-owned images, and uses the existing
AB3 stacking rules for integer `z-index` on both schemes. Automatic fixed and
sticky stacking contexts remain deferred. The retained layout key includes
viewport height and placement inputs. Resizing can produce new fixed geometry
and the next equivalent frame can reuse it. See
[CSS Positioned Layout Level 3 §2.2](https://www.w3.org/TR/2025/WD-css-position-3-20251007/#painting-order).

`to_fixed_sticky_positioning_debug_snapshot` records decisions in generated
tree order. Fixed rows show the resolved viewport reference, static anchor,
insets and resulting rectangle, or identify deferred placement. Sticky rows
show the normal-flow reference, computed insets, flow and visual rectangles,
and the deferred scroll adjustment. Geometry for line-owned boxes follows
the existing prelayout conventions. The
[layout/static-positioning fixture](../../crates/conformance/fixtures/layout-static-positioning.fixture.json)
compares viewport anchoring and normal-flow rectangles at zero scroll, where
its sticky element already lies within the specified inset.

Dynamic viewport attachment during scrolling, transform-established fixed
references, and repetition in paged media remain deferred. Fixed descendants
inside line-placed atomic inline subtrees require a cross-scope geometry
handoff and stay deferred, as do box-owned native inline controls. The AN5
limits on static anchors, overflow clip escape and positioned sizing still
apply.
