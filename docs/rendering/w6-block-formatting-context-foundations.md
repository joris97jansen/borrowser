# W6: Block Formatting Context Foundations

This contract covers W6 box-tree metadata and AL4 block container layout
([#1155](https://github.com/joris97jansen/borrowser/issues/1155)).
[AL1](al1-normal-flow-layout-contract.md) defines phase ownership, and
[W5](w5-containing-block-relationships.md) defines containing-block identity.

CSS supplies computed styles. Layout generates boxes, assigns contexts and
containing blocks, and resolves geometry. Paint consumes the resulting
rectangles and clip metadata. The model follows the corresponding rules in
[CSS 2.2 §9.4.1](https://www.w3.org/TR/CSS22/visuren.html#block-formatting),
[§10.1](https://www.w3.org/TR/CSS22/visudet.html#containing-block-details),
[§10.3.3](https://www.w3.org/TR/CSS22/visudet.html#blockwidth),
[§10.5–10.6](https://www.w3.org/TR/CSS22/visudet.html#the-height-property), and
[CSS Overflow Level 3 §3.1](https://www.w3.org/TR/css-overflow-3/#overflow-properties)
within the supported subset below.

Related code:
- `crates/layout/src/box_tree/`
- `crates/layout/src/lib.rs`
- `crates/layout/src/inline/refine.rs`
- `crates/layout/src/inline/tokens.rs`

Related documents:
- `docs/rendering/w1-box-tree-layout-model-contract.md`
- `docs/rendering/w2-structured-box-tree-data-structures.md`
- `docs/rendering/w3-display-to-box-generation-behavior.md`
- `docs/rendering/w4-anonymous-box-generation-supported-subset.md`
- `docs/rendering/w5-containing-block-relationships.md`
- `docs/rendering/w7-inline-formatting-context-foundations.md`
- `docs/rendering/w8-box-generation-formatting-debug-surfaces.md`
- `docs/rendering/w9-box-tree-invariants-extension-hooks.md`
- `docs/rendering/v1-rendering-architecture-ownership-phase-contracts.md`
- `docs/rendering/v2-rendering-pipeline-phase-output-models.md`
- `docs/rendering/v6-deterministic-debug-surfaces-and-phase-regression-coverage.md`
- `docs/rendering/v7-rendering-pipeline-invariants-and-extension-hooks.md`

## Purpose

W6 makes block formatting context data explicit generated-box metadata. AL4
uses generated participation and containing-block relationships to lay out the
supported block children.

The current pipeline shape is:

```text
StyledNode
  -> DisplayBoxGeneration
  -> BoxTree with parent/child, containing-block, and formatting-context links
  -> LayoutBox geometry projection
  -> block/inline geometry refinement
```

Formatting-context assignment belongs to Layout's box generation pass.

## Current Model

Each generated `BoxNode` records:

- `formatting_context: Option<FormattingContextId>`
- `establishes_formatting_context: Option<FormattingContextKind>`
- `block_formatting_participation: BlockFormattingParticipation`

`FormattingContextId` is a frame-local wrapper around the generated `BoxId`
that establishes the context. It is intentionally distinct from DOM node ID,
parent `BoxId`, and `ContainingBlockId`.

`FormattingContextKind::Block` represents an independent block formatting
scope in the supported subset. A box can participate in an outer context and
establish a separate inner one.

## Establishment and participation

`BoxTree` owns the frame-local `FormattingContextId` and
`FormattingContextKind`. The ID refers to the generated box that establishes
the context. A box can participate in an outer context and establish a separate
inner one. Containing-block identity and inline formatting contexts have their
own IDs.

| Generated box | Context for its contents |
| --- | --- |
| Synthetic document root and document element | Block, with the document root modeling the initial scope |
| Standalone block or list-item passed as the layout root | Block |
| Non-replaced inline-block | Block |
| Block or list-item with computed `overflow: hidden\|scroll\|auto` | Block |
| Ordinary block or list-item with `visible` or `clip`, and anonymous block | Shares its enclosing context |
| Flex container | Flex under the existing Z contracts |

Inline boxes, inline replaced boxes, text, and markers establish no block
context. A normal-flow participant records the nearest context established by
an ancestor. Absolute and fixed boxes have no outer normal-flow context
membership. Their generated descendants and positioning metadata remain
available under [Y6](y6-out-of-flow-layout-participation-groundwork.md).
The [generated block and inline roles](w3-display-to-box-generation-behavior.md)
continue to control participation within each context.

## Block Participation

`BlockFormattingParticipation` records the supported block-flow role of each
generated box:

- `Root` seeds the initial block formatting context.
- `BlockLevel` participates as a block-level normal-flow child.
- `InlineLevel` participates in the inline flow of the current block scope.
- `AtomicInline` participates as an atomic inline-level box. A non-replaced
  inline-block also establishes a block context for its descendants.
- `None` is reserved for generated boxes outside the current block-flow subset.

Block geometry refinement consumes this metadata when deciding which children
belong to inline layout and which in-flow block children advance the block
cursor.

## LayoutBox Projection

The geometry projection preserves the W6 metadata:

- `LayoutBox::formatting_context()`
- `LayoutBox::establishes_formatting_context()`
- `LayoutBox::block_formatting_participation()`

## Block container geometry

A normal-flow block child receives its containing block's content-box origin
and used width. Layout passes the containing-block identity and definite or
indefinite size bases in a `ConstraintSpace`. The child's signed horizontal
margins move its border box and adjust the available width independently of
the percentage width basis. An ordinary auto width fills the available width
after margins, border, and padding, with its content width floored at zero.
Explicit width resolves the content box, including supported percentage
min/max-width adjustments. The current horizontal layout places blocks from
the left content edge.

Layout visits generated in-flow block children in order. It advances locally
from the parent's content start, applies
[Y3's adjoining margin groups](y3-margin-collapsing-supported-subset.md),
and projects each child's border start into document coordinates. An auto
height uses measured inline content where applicable and the block progression
through the final in-flow child's bottom margin, floored at zero. Explicit
height sets the content-box height while descendants still lay out. A
percentage height can use a parent's authored fixed height or resolved
percentage height, including zero, before its children are measured.
An indefinite basis falls back to auto content height and records the
deferred sizing reason. With
[AN3 initial containing-block geometry](an3-containing-block-resolution.md#geometry-and-percentage-bases),
a supplied viewport height also resolves supported root percentages.

AL3 wrappers enter the same placement pass as other block children.
Their inherited text inputs feed the current inline engine. Their own
box-model edges are neutral and their overflow policy is visible.
[W4 anonymous box rules](w4-anonymous-box-generation-supported-subset.md)

Layout exposes the content, padding, border, and signed-margin edges of placed
blocks through `LayoutBox::block_box_geometry`. Margin rectangle extents are
floored at zero. Sibling collapse affects placement while the margin rectangle
describes the box's own used margins. The current coordinate projection uses
finite `f32` values, so distinct far-away edges can round to the same position.
The block pass accumulates geometry in container-local coordinates and bounds
unrepresentable size and position arithmetic.

[Y4 overflow](y4-overflow-semantics-supported-subset.md) exposes the computed
policy and derives supported clipping from the laid-out border box.
[AN7 float placement](an7-float-placement.md) supplies margin-box exclusions,
line avoidance and float extent for independent block formatting contexts.
[AN8 clearance](an7-float-placement.md#an8-clearance) resolves physical
`clear` before laying out a block's contents. Scroll behavior remains deferred.
Relative and sticky boxes keep their normal-flow positions. Supported
[AN4 relative offsets](an4-relative-positioning.md) move the visual geometry
of relative boxes.
Absolute and fixed boxes contribute no block height. Layout marks the whole
subtree as deferred and includes its source and positioning relationships in
debug output. Paint, hit testing, and retained geometry consumers receive
no box rectangles or clips for deferred boxes.

## Debug Surface

`BoxTree::to_debug_snapshot()` and `LayoutPhaseOutput::to_debug_snapshot()`
include:

- `fc=<box-id|none>`
- `establishes-fc=<block|flex|none>`
- `block-participation=<root|block-level|inline-level|atomic-inline|none>`

The advanced-flow snapshot also exposes containing-block identities, margin
collapse, overflow policy, and the block rectangles. These snapshots are
internal regression contracts in deterministic tree order.

## Deferred Work

AL5 covers [adjoining margins](y3-margin-collapsing-supported-subset.md) at
supported parent and child edges and through empty blocks. Full float-aware
BFC extent, positioned geometry, `flow-root`, containment, scrolling, and
fragmentation remain deferred. The
[feature gap tracker](../engine-feature-gap-tracker.md#al4-normal-flow-block-layout-1155)
records limitations and fallbacks.

## Regression Surface

The layout crate tests cover:

- document root seeding the initial block formatting context
- document element/root-element bridge establishing a block formatting context
- ordinary block-level boxes participating without establishing block scopes
- inline boxes and text retaining the nearest block context without
  establishing one
- inline-blocks participating atomically while establishing a block context for
  descendants
- anonymous block boxes participating without establishing block scopes
- projection of formatting-context metadata into `LayoutBox`
- deterministic debug snapshots exposing formatting-context metadata

AL4 regressions additionally cover nested containing blocks, all four box
rectangles, fixed and auto sizing, definite including zero and indefinite
percentage heights, anonymous wrappers, and ignored or deferred input.
The [layout/normal-block-flow fixture](../../crates/conformance/fixtures/layout-normal-block-flow.fixture.json)
checks authored static HTML and CSS through Browser's retained layout output
against an independently derived border-box projection.
