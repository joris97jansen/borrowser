# AA7: Deterministic Paint Ordering And Layering Rules

Last updated: 2026-12-20
Status: implemented deterministic ordering contract for Milestone AA issue 7

This document formalizes the paint ordering rules for Borrowser's current AA
supported paint subset. It strengthens the AA1 paint ordering contract and AA2
paint primitive model without introducing full CSS painting order, stacking
contexts, `z-index`, opacity, transforms, compositing, retained display lists,
GPU layers, or pixel snapshot infrastructure.

Related code:
- `crates/gfx/src/paint/contracts.rs`
- `crates/gfx/src/paint/debug.rs`
- `crates/gfx/src/paint/primitives.rs`
- `crates/gfx/src/paint/mod.rs`
- `crates/gfx/src/paint/inline.rs`
- `crates/gfx/src/paint/sequence.rs`
- `crates/gfx/src/paint/image_placement.rs`
- `crates/gfx/src/paint/replaced.rs`
- `crates/gfx/src/paint/images.rs`
- `crates/gfx/src/paint/text_control.rs`
- `crates/layout/src/layout_box.rs`
- `crates/layout/src/inline/types.rs`

Related documents:
- `docs/rendering/aa1-paint-model-architecture-ordering-contracts.md`
- `docs/rendering/aa2-paint-primitives-input-model.md`
- `docs/rendering/aa3-border-rendering-box-decoration.md`
- `docs/rendering/aa4-outline-rendering-box-decoration.md`
- `docs/rendering/aa5-text-decoration-rendering-subset.md`
- `docs/rendering/aa6-overflow-clipping-paint-behavior.md`
- `docs/rendering/aa8-paint-debug-visual-regression-surface.md`
- `docs/rendering/ab1-stacking-layering-invalidation-architecture.md`
- `docs/rendering/ab3-z-order-layering-semantics.md`
- `docs/rendering/ab4-stacking-context-paint-order.md`
- `docs/rendering/y4-overflow-semantics-supported-subset.md`

## Supported Ordering Contract

Paint order is a consequence of layout-owned traversal order plus paint-owned
per-box sequencing rules. Paint must not sort primitives after construction to
manufacture determinism.

For each paintable layout box, the supported AA order is:

1. box background
2. box border
3. list marker
4. overflow clip for contents and descendants
5. inline formatting content
6. child subtrees in layout child order
7. box outline

The explicit contract representation is `PaintOrderPhase` in
`crates/gfx/src/paint/contracts.rs`. It is a contract, debug, and enforcement
concept. It is not a display-list sort key, retained layer id, stacking context,
or compositor layer.

## Inline And Replaced Content

Inline formatting content is ordered by the layout-owned inline fragment
sequence. For the current supported subset:

- text fragments paint as text primitives;
- decorated text fragments paint underline and overline before text and
  line-through after text;
- inline boxes paint at their inline fragment position;
- replaced fragments, images, and text controls paint as current supported
  inline paint items at their inline fragment position.

AA7 does not define finer-grained global ordering for replaced element internals
than the current immediate fragment paint path already exposes.

### AK8 mixed inline sequences

[AK8](../platform/ak8-image-painting.md) resolves the enclosing generated
container for flattened text, including collapsed spaces and split runs.
The [decoration strokes](am9-text-decoration.md) stay with their run. Atomic fragments use their own
generated box. A shared walk groups the runs in line order for their AB4
context source before even the first negative slot executes. The formatting
host remains the structural text label. Inline blocks place their entire
in-context subtree at the fragment, with translated clips. An atomic that
starts a child context executes only through that slot. Ordinary recursion
skips both placed and omitted inline atomics. Box-owned images draw once
in the contents phase.

AL9 interleaves ordinary inline slice backgrounds and borders with those
runs. Each slice draws before its descendants in that line, inside the
formatting host's content clip. Its decoration uses the source box's AB4
context and the slice geometry supplied by Layout. This follows the
supported inline subset of [CSS 2.2 Appendix E](https://www.w3.org/TR/CSS22/zindex.html#painting-order).

## Overflow Clips

Overflow clipping is a scoped paint execution context, not a stacking context,
layer, compositor concept, or retained clip node.

A box's own overflow clip applies to:

- inline content emitted for that box;
- child subtrees in layout child order;
- descendant painting reached through those children, including descendant
  outlines.

A box's own overflow clip does not apply to:

- the box's own background;
- the box's own border;
- the box's own list marker;
- the box's own outline.

Ancestor clips remain active for descendant painting. Paint consumes
layout-owned `OverflowClip` metadata; it must not inspect raw CSS overflow
values or decide whether a box clips.

## Semantic And Immediate Alignment

The semantic paint model and immediate backend painting must remain aligned:

- `PaintInput::to_order_debug_snapshot()` walks the semantic `PaintTree`
  through the AB4 resolved stacking-context slot order;
- immediate painting follows the same AB4 slot order and the same per-box
  sequence in the shared Paint traversal;
- regression tests cover both semantic order and immediate output order.

The order debug snapshot is a stable regression surface. It is not a public API,
retained display list, scene graph, command buffer, or compositor artifact.
AA8 extends this with a paint-operation debug snapshot that uses the same
paint-owned ordering rules while remaining structural and backend-independent.
AB3 defines the supported positioned integer `z-index` child contexts. AB4
routes order snapshots, operation snapshots, and immediate painting through the
same paint-owned `StackingContextTree::ordered_slots` traversal.

## Determinism Invariants

For a fixed DOM, computed style tree, layout output, viewport, text measurer,
resource state, and input state:

- layout tree traversal order is deterministic;
- sibling order comes from layout-owned child order;
- inline item order comes from layout-owned inline fragment order;
- paint-owned sequencing emits pre-content primitives before contents and
  child subtrees;
- outlines are emitted after child subtrees for the supported AA subset;
- overflow clips scope contents and descendants without moving parent-owned
  background, border, list marker, or outline into the box's own clip;
- semantic paint order snapshots are deterministic across construction runs;
- immediate backend rectangle paint order is deterministic for representative
  supported scenarios.
- child stacking-context roots are emitted through their AB4 child-context
  slots, not through parent source-subtree traversal.

## Deliberate Exclusions

AA7 deliberately does not implement:

- full CSS painting order;
- full CSS stacking contexts;
- full CSS `z-index` behavior beyond AB3's positioned integer subset;
- opacity layering;
- transforms;
- compositing;
- GPU layer trees;
- retained display lists;
- retained paint scenes;
- scrollbars or scroll offset painting;
- pixel or visual snapshot infrastructure;
- border-radius or background clipping refinements;
- broad replaced-control internal ordering beyond current supported inline
  paint item behavior.

Those features must extend the AB1/AB3 stacking, layering, and invalidation
architecture before changing traversal or layering behavior.
