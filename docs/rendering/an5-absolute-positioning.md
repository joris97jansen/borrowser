# AN5 absolute positioning (#1176)

Layout preserves absolute boxes in the generated tree and in the out-of-flow
participant registry. Block placement, margin collapse, flex item collection,
inline line fitting and the document flow extent exclude them. An absolute
box with used geometry establishes its own formatting context. Supported
inline and inline-block boxes blockify before their children are formatted.
See [CSS 2.2 §§9.6–9.7](https://www.w3.org/TR/CSS22/visuren.html#absolute-positioning).

After normal flow, Layout walks the generated tree in order. Absolute boxes
use the [AN3 padding-box or initial reference](an3-containing-block-resolution.md).
The pass sizes each absolute subtree before resolving its descendants against
it. An absolute box with explicit insets follows the relative movement of its
reference on that axis. A static anchor follows the placement of its flow
container. Paint consumes the resulting visual rectangles, clips and inline
contents through the existing handoff. The existing semantic stacking pass
uses positioned participation and computed integer `z-index`.

## Insets and sizing

| Case | Used behavior |
| --- | --- |
| A start inset resolves | Place the margin edge from `left` or `top`. These sides take precedence over opposing insets when the box already has a definite size in horizontal LTR flow. |
| Only an end inset resolves and the axis has a definite basis | Place the trailing margin edge from `right` or `bottom` using the used border extent. |
| The axis has no usable inset | Use the static margin anchor. |
| Both insets resolve for an auto axis of a non-replaced box | Fill the space between insets after margins, border and padding. Clamp the content size to zero at minimum and apply supported width constraints. |
| Auto width without opposing insets | Use the existing min-content and max-content shrink-to-fit resolver with the space remaining after insets and margins. Its precision is limited to the engine's intrinsic contributions. |
| Auto height without opposing insets | Use the local flow's content height. |
| Replaced image | Use AK intrinsic sizing and aspect-ratio transfer against the same percentage bases. Opposing insets do not stretch its automatic size. |

Percentage insets and sizes resolve against the width or height of the
selected reference. For a positioned ancestor this includes padding and can
use a content-derived height. With an indefinite viewport height, percentage
vertical insets behave as auto. A bottom inset alone needs a definite height
for end anchoring. Vertical percentage sizing follows the existing fallback
for an indefinite basis. A definite zero viewport height remains a valid
basis. See [CSS 2.2 §§10.3.7–10.3.8](https://www.w3.org/TR/CSS22/visudet.html#abs-non-replaced-width)
and [§§10.6.4–10.6.5](https://www.w3.org/TR/CSS22/visudet.html#abs-non-replaced-height).

For block flow, the static anchor uses the content inline start and the block
cursor at the box's generated position. Capturing the anchor leaves the cursor
and pending collapse group intact. Inline contexts and the supported row flex
context use the content start as their static fallback. This approximation
does not reconstruct a hypothetical inline fragment or flex alignment
rectangle. See [CSS Positioned Layout 3 §3.5.2](https://www.w3.org/TR/2025/WD-css-position-3-20251007/#staticpos-rect).

## Retention and limits

Retained Layout preserves placement and debug evidence. The internal
`to_absolute_positioning_debug_snapshot` lists boxes in generated order with
the selected containing block and its bases, static anchor, resolved physical
insets, used content size and visual border rectangle. Deferred boxes have
their own entries. Coordinates inside a placed atomic inline subtree are
reported in its prelayout space until the host line projects the fragment.

Full intrinsic sizing, distributed auto margins, fragmented inline references
and line-accurate static positioning remain deferred. A box that needs to
cross an atomic inline placement scope stays deferred. Box-owned native form
control replacement, escaping intervening overflow clips, scrollable overflow
recomputation, writing-mode remapping, and paged positioning remain open.
[AN6](an6-fixed-sticky-positioning.md) uses the same sizing and inset rules
for fixed boxes with the viewport reference.
