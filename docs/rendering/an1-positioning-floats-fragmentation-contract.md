# AN1 positioning, floats, containing blocks and fragmentation

This contract defines the static-rendering scope for Milestone AN. The behavior
below is the target for AN2–AN10. AN1 records the design and boundary
invariants. [Milestone AN](https://github.com/joris97jansen/borrowser/milestone/100)

## Starting point

AL supplies generated boxes, anonymous wrappers, normal-flow block and inline
formatting, used sizing, margin collapse and replaced-element layout. AN
extends those Layout paths with explicit containing-block geometry,
positioning and float participation. AM supplies text measurement and break
opportunities to Layout. Float avoidance can change the width or origin of a
line, and fragmentation can change its placement. Layout uses the same text
inputs to fit lines, place baselines and produce positioned text fragments for
Paint. [AL1 normal flow](al1-normal-flow-layout-contract.md) ·
[AM1 typography](am1-text-fonts-line-breaking-and-typography-contract.md)

Today Layout already records normal-flow and positioned containing-block
relationships. It registers absolute and fixed boxes as deferred participants,
preserving their subtrees without contributing to parent flow or supplying
paintable geometry. The document root stands in for the initial containing
block in that lookup. The current layout input supplies available width and
the output reports a separate document rectangle. These relationships precede
explicit initial containing block geometry and final positioned placement.
Paint already has semantic stacking for the supported positioned integer
`z-index` subset. [W5 containing blocks](w5-containing-block-relationships.md) ·
[Y5 positioned relationships](y5-positioned-containing-block-logic.md) ·
[Y6 deferred participants](y6-out-of-flow-layout-participation-groundwork.md) ·
[Layout phase model](../../crates/layout/src/phase.rs) ·
[AB3 stacking](ab3-z-order-layering-semantics.md)

## Ownership

| Subsystem | Responsibility |
| --- | --- |
| CSS | Owns property metadata, parsing, cascade, defaulting, computed values and invalidation impact for position, insets, floats, clear, stacking and break controls. Supplies typed computed inputs, preserving values whose used resolution requires geometry. |
| Layout | Resolves containing blocks and their geometry, including the initial containing block. Owns flow participation, relative offsets, absolute layout, static fixed placement and sticky representation. Owns float placement and avoidance, clearance, fragmentation contexts, box fragment generation, used geometry and the corresponding Layout debug output. Builds and materializes its retained output. |
| Browser/runtime | Supplies frame environment and resource inputs, manages retained artifact lifetime and compatibility, propagates dirty state, plans and schedules work, and correlates phase-owned debug output. |
| Paint | Consumes final geometry, positioned box and text fragments, clipping metadata, stacking inputs and paint-order inputs. Interprets semantic stacking and paint order and emits draw operations. |

## Vocabulary

| Term | Borrowser meaning |
| --- | --- |
| Normal-flow box | A generated participant sized and placed by its enclosing formatting context, contributing to that flow according to its role. This includes in-flow relative and sticky boxes. |
| Relatively positioned box | An in-flow box with a Layout-owned visual offset. Its unshifted geometry still governs surrounding flow. |
| Out-of-flow positioned box | An absolute or fixed box with a separate placement calculation. It contributes no ordinary size or position to its parent's flow. Its generated subtree can lay out its own contents. |
| Float | A box placed to one side by block formatting. It leaves ordinary flow placement and affects the available space for other participants through float avoidance and clearance. It has a distinct placement role from absolute or fixed boxes. |
| Containing block | The Layout-resolved reference rectangle for sizing or positioning a box. A generated ancestor can establish it, and its edges and definite dimensions depend on the layout rules that select it. |
| Initial containing block | The document's initial geometry reference. In continuous screen layout it comes from the layout viewport at the canvas origin. It also provides the fallback for absolute positioning when no ancestor establishes the applicable containing block. |
| Formatting context | The scope in which related boxes participate under a set of placement and sizing rules, such as a block or inline formatting context. It determines which floats can affect participants. |
| Fragmentation context | The ordered sequence of fragmentainers across which Layout can continue a flow. It governs breaks and continuation across available regions. |
| Fragmentainer | One region in a fragmentation context that receives part or all of a flow, such as a page area or column. |
| Box fragment | The physical placement of a portion of a generated box. It carries used geometry and its association with the box and, in fragmented flow, its fragmentainer. |
| Paint stacking input | A fact used by Paint to establish stacking and order, such as an effective positioning role, computed `z-index` or stable generated order. Paint uses these facts to construct its semantic stacking model. |

A box can occupy an inline formatting context, use an ancestor's containing
block and produce fragments in a separate fragmentation context. Each
relationship answers a different layout question.

## AN behavior

### Containing blocks and positioning

AN2 provides typed `position`, physical insets, `float`, `clear` and break
controls, building on the existing `z-index` input. CSS owns any supported
shorthand or alias expansion. Layout and Paint consume computed values for
their respective work. AN3 extends the existing Layout relationships
with explicit reference geometry and dimension definiteness. Normal-flow
block and inline participation uses the applicable formatting-context rules.
The continuous screen input supplies the viewport facts from which Layout
establishes initial containing block geometry. Document content extent is
independently determined by layout. Layout records the selected basis for
supported percentage size and inset resolution and records any fallback or
unsupported case.
[AN2 supported values and invalidation](../css/an2-placement-property-inputs.md) records the implemented CSS subset.
[AN3 containing block resolution](an3-containing-block-resolution.md) records the reference geometry, percentage bases and fallbacks.

- **Relative (AN4).** Lay out the box in flow and apply supported inset offsets
  to its visual placement. Preserve sibling placement and the box's original
  contribution to normal-flow sizing. Descendant geometry and clipping follow
  the resulting placement as applicable.
- **Absolute (AN5).** Reuse the generated-tree participation and
  containing-block relationships. Capture the static position where the
  supported auto-inset cases need it. Size and place the box against the
  nearest eligible generated ancestor's positioning containing block or the
  initial containing block. A supported non-inline ancestor establishes the
  reference at its padding edge. Placement uses explicit Layout inputs for
  insets, used sizes and any static-position fallback.
- **Fixed and sticky (AN6).** Fixed boxes are out of flow and use a
  viewport-based fixed reference in the supported continuous static target.
  That reference can share geometry with the screen initial containing
  block. It has its own positioning role for future viewport or page
  behavior. Sticky boxes retain their normal-flow placement and
  containing-block relationship. A static representation records sticky
  intent and the deferral of scroll-dependent adjustment.
  [AN6 fixed and sticky placement](an6-fixed-sticky-positioning.md) records
  the viewport, inset and Paint contracts for this subset.

References for the placement model are
[CSS 2.2 §10.1](https://www.w3.org/TR/CSS22/visudet.html#containing-block-details)
and [CSS Positioned Layout Level 3 §§2–4](https://www.w3.org/TR/2025/WD-css-position-3-20251007/#position-property),
the 7 October 2025 Working Draft.

### Floats and clear

AN7 places supported left and right floats in generated order and tracks
their occupied areas within the block formatting context. The owning Layout
paths use those areas to fit inline lines and to place blocks where the
formatting rules require avoidance. Ordinary block boxes and the lines they
contain can respond differently to the same float. Text measurement and
candidate breaks still come from the AM handoff.
[AN7 float placement and avoidance](an7-float-placement.md) describes the
implemented behavior and its limits.

AN8 uses earlier floats in the same block formatting context for supported
`clear: left`, `right` and `both` placement. `clear: none` requests no
clearance. Layout owns the required displacement and accounts for clearance
in the existing block and margin-collapse rules. Floats in an independent
formatting context do not contribute clearance to the enclosing one.
[AN8 clearance](an7-float-placement.md#an8-clearance) defines the implemented
margin interactions and the retained debug record.
[CSS 2.2 §§9.4–9.5](https://www.w3.org/TR/CSS22/visuren.html#normal-flow)

### Fragmentation

AN9 introduces a Layout-owned fragment model that can represent one or more
physical placements for a box. Continuous layout supplies the single-fragment
case for unsplit boxes, including supported replaced, positioned and floated
boxes with used geometry. Existing inline and text fragments within lines keep
their AM placement and source relationships. They do not imply a break between
fragmentainers. Used fragment geometry and its applicable clip stay associated
with the originating box.

Layout associates supported `break-before`, `break-after` and
`break-inside` inputs with the applicable boxes and records candidate
breaks. These facts can be exposed in continuous layout without executing a
page or column break. Where break execution is supported, Layout selects the
break and owns the continuation and the resulting placements. Layout also
owns any future rules for fragmenting positioned and floated content.
[AN9 continuous fragments](an9-continuous-fragment-output.md) records the
implemented projection and break metadata.
[CSS Fragmentation Level 3 §§2–4](https://www.w3.org/TR/2018/CR-css-break-3-20181204/#fragmentation-model),
the 4 December 2018 Candidate Recommendation.

## Layout-to-Paint and retained rendering

AN10 extends the existing `LayoutPhaseOutput` → `PaintPhaseInput` handoff
with Layout's used geometry, fragment placements and clip metadata. Paint
combines the supplied geometry and ordering facts with computed visual
inputs to build its stacking and paint sequence. This includes the applicable
placement role, generated order, fragment order and `z-index`.
[AA1 paint model](aa1-paint-model-architecture-ordering-contracts.md) ·
[AB1 stacking architecture](ab1-stacking-layering-invalidation-architecture.md)

- Paint uses Layout's final placements. A paint scene must never resolve
  containing blocks or insets, perform float avoidance or clearance, select
  fragmentainer breaks, or manufacture geometry for a deferred participant.
  Its coordinate mapping and semantic stacking operate on supplied placements.
- Browser/runtime invalidates and schedules Layout when CSS reports a
  layout-affecting change or relevant geometry inputs change. Layout derives
  each new placement. Runtime invalidates dependent Paint when geometry,
  clips or participation can change. A paint-order-only change can reuse
  compatible, clean Layout output. On incompatible or failed materialization,
  runtime schedules recomputation and withholds stale output.
- Retained Layout reuse is compatible only when the inputs governing its
  placements remain compatible. In particular, environment dimensions used
  for initial containing block or fragmentainer geometry must participate in
  that check. Runtime assembles input facts and consumes phase results.
  It must never choose placements or patch the geometry of a retained artifact.

These are review invariants for the normal and retained rendering paths.
[AN10 closeout](an10-positioning-floats-fragmentation-closeout.md) records the
implemented behavior and its evidence.
[AC6 retained Layout](ac6-retained-layout-artifact-foundation.md) ·
[AC7 retained Paint](ac7-retained-paint-artifact-reuse-repaint-planning.md) ·
[AD7 CSS invalidation impact](../css/ad7-css-owned-invalidation-impact-classification.md)

AN implementation issues should assert the decision at its owning phase and
verify that downstream output consumes it. Useful cases include a relative
offset that leaves sibling flow unchanged, a fixed box whose reference is
independent of document height, a float that narrows an inline line, a clear
operation isolated to its formatting context, and continuous fragment output
with a break hint. AN10 adds AG-compatible cases and retained invalidation
checks. Layout snapshots report containing blocks and resolved bases, flow
and visual placement, floats, clearance, fragments and deferred decisions in
deterministic order. Paint reports its order and clip use. Browser/runtime
correlates these with work and reuse decisions. Snapshots are internal
regression contracts with frame-local identities.
[AG5 comparison projections](../conformance/ag5-phase-comparison-projections.md)

## Deferred behavior and extension points

- Transforms and transform-created containing blocks, anchor positioning
  and top-layer behavior are outside AN. Later features can extend the
  Layout resolver's set of containing-block bases and the semantic stacking
  inputs consumed by Paint.
- Complete sticky scrolling and complete scroll containers are outside AN.
  Dynamic sticky placement will need explicit scrollport geometry and scroll
  state inputs to Layout.
- Paged media execution, full multi-column layout, CSS regions and complete
  fragmentation are outside AN. Future layout models can supply fragmentainer
  constraints and use Layout continuation output. AQ's print environment
  distinguishes the page box used by media queries from the page area used
  by paged Layout. [AQ print foundations](aq1-responsive-rendering-contract.md#layout-and-print)
- Logical inset and float/clear remapping and full positioned sizing,
  including general shrink-to-fit and fragmented inline containing blocks,
  are deferred. Complete float and clearance interactions remain beyond the
  supported block and inline cases.
- Full paint-order compatibility, GPU/compositor layers and GPU positioning
  are outside AN. Paint fidelity and display-list/compositor work can consume
  the semantic fragment, clip and stacking output.

Track shipped coverage and remaining gaps in the
[engine feature gap tracker](../engine-feature-gap-tracker.md#layout).
