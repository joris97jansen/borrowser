# Y3 and AL5 margin collapsing

Layout applies [CSS 2.2 §8.3.1](https://www.w3.org/TR/CSS22/box.html#collapsing-margins)
to supported horizontal-writing-mode block flow. Adjacent vertical margins
form an adjoining group. Its used advance is the largest positive margin
plus the most negative margin, with zero for an absent sign. Layout carries
both extremes when merging groups. Adding intermediate advances or taking
their maximum could lose a negative contribution. Horizontal margins remain
independent.

## Supported connections

| Connection | Conditions |
| --- | --- |
| Adjacent siblings | In-flow block-level boxes in the same parent's block flow. Deferred absolute and fixed children are skipped. A block-level formatting root or block image can still participate through its outer margins. |
| Parent and first child | Ordinary in-flow block parent and its first in-flow block child, with zero top border and padding on the parent. The child's adjoining group contributes to the parent's top margin. |
| Parent and last child | Ordinary in-flow block parent with computed `height: auto` and zero bottom border and padding, with an in-flow block child at the end. The child's adjoining group contributes to the parent's bottom margin. |
| Through an empty block | Ordinary block with zero vertical padding and border, computed auto or zero pixel height, and either no in-flow children or only children whose margins collapse through. Left and right padding and borders are permitted. |

Parent-edge and empty-block connections stop at the document element,
standalone layout roots, independent formatting contexts, flex items, and
supported replaced boxes. List items with generated markers keep their
internal margins separate for the current marker model. Generated inline
content stops collapse through its container. An anonymous block wrapping
an inline run contributes its own box to block flow and separates the
margins on either side of the run. Whitespace-only runs removed by box
generation contribute no box.

Computed `overflow: hidden`, `auto`, and `scroll` establish independent
contexts for block contents. `overflow: clip` provides clipping and leaves
adjoining rules in effect, as described in
[CSS Overflow Level 3 §3.1](https://www.w3.org/TR/css-overflow-3/#overflow-properties).

## Placement and debug output

Layout computes block margin groups during bottom-up projection of the
generated tree. Block placement consumes these groups in flow order. A
through block keeps its group pending for the next sibling. Its border
position uses the margins preceding its bottom edge, or the parent's content
start if its margins adjoin the parent's top. The group's eventual placement
advance is independent of the through box's border position.

A parent starts its first adjoining block group at its own content start.
A trailing group that joins the parent's bottom margin contributes outside
the parent. Its auto height ends at the last non-through child's bottom
border, or zero when every child collapses through. See
[CSS 2.2 §10.6.3](https://www.w3.org/TR/CSS22/visudet.html#normal-block).
Layout accumulates local advances in flow order and clamps the used content
height at zero. Each box's margin rectangle stays based on its own used
margins. Paint and hit testing consume the final geometry.

The advanced-flow snapshot shows sibling decisions as part of the border
placement record. It shows parent/child and through groups on the owning
box, with the case, signed extremes, and resulting margin. The retained
layout artifact preserves these records with the geometry.

## Deferred cases

- Float placement and clearance remain deferred in Layout. The
  [computed AN2 inputs](../css/an2-placement-property-inputs.md) leave current
  adjoining groups unchanged. Layout will apply clearance when deciding
  which margins adjoin.
- Standalone `display: flow-root`, fragmentation, and vertical writing modes
  are deferred. The CSS cascade uses its existing supported display fallback
  when it encounters `flow-root`.
- Authored percentage heights separate the bottom and through connections,
  even when an indefinite containing height yields an auto used height.
  CSS minimum and maximum heights and more general height-dependent collapse
  are deferred.
- Inline boxes that ultimately produce no contributing line are treated
  conservatively as separators when box generation retains them. Full
  line-box-dependent adjoining rules await the expanded inline model.
- Full sizing of BFC roots with overlapping or negative block margins and
  root/body viewport propagation are outside the subset.
