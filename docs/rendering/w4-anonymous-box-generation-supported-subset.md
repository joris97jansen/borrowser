# W4: Anonymous Box Generation For The Supported Subset

Last updated: 2026-12-25

Status: implemented anonymous block generation for Milestone W issue 4

This document defines the anonymous box generation rules currently supported by
Borrowser's layout-owned `BoxTree` generation step.

Related code:
- `crates/layout/src/box_tree/builder.rs`
- `crates/layout/src/lib.rs`
- `crates/layout/src/inline/refine.rs`
- `crates/layout/src/inline/tokens.rs`
- `crates/gfx/src/paint/mod.rs`
- `crates/gfx/src/paint/inline.rs`

Related documents:
- `docs/rendering/w1-box-tree-layout-model-contract.md`
- `docs/rendering/w2-structured-box-tree-data-structures.md`
- `docs/rendering/w3-display-to-box-generation-behavior.md`
- `docs/rendering/w5-containing-block-relationships.md`
- `docs/rendering/w6-block-formatting-context-foundations.md`
- `docs/rendering/w7-inline-formatting-context-foundations.md`
- `docs/rendering/w8-box-generation-formatting-debug-surfaces.md`
- `docs/rendering/w9-box-tree-invariants-extension-hooks.md`
- `docs/rendering/v1-rendering-architecture-ownership-phase-contracts.md`
- `docs/rendering/v2-rendering-pipeline-phase-output-models.md`
- `docs/rendering/v6-deterministic-debug-surfaces-and-phase-regression-coverage.md`
- `docs/rendering/v7-rendering-pipeline-invariants-and-extension-hooks.md`

## Purpose

W4 makes anonymous boxes explicit generated `BoxNode`s instead of letting mixed
block/inline behavior emerge from DOM traversal. Anonymous boxes are generated
inside the box tree, before geometry projection:

```text
StyledNode
  -> DisplayBoxGeneration
  -> principal BoxNode stream
  -> anonymous box normalization
  -> BoxTree
  -> LayoutBox geometry projection
```

## Supported Rule

For the current supported subset, Borrowser generates anonymous block boxes for
mixed in-flow block-level and inline-level direct children of a block container.

The rule is:

- A supported block container with both in-flow categories wraps each in-flow
  inline run. An in-flow inline child opens a wrapper and an in-flow block
  child closes it.
- A container with only one in-flow category needs no wrapper. An all-inline
  group uses the existing direct inline formatting path.
- Suppressed children generate no boxes and do not affect either lookahead.
- Absolute and fixed children still generate boxes. During mixed-run routing
  they join the current wrapper while it is open and stay under the original
  container otherwise. They never open or close a wrapper. The static wrapper
  leaves the Y6 positioned containing-block rules in force. List marker
  ordinals follow the original styled list parent and generated source order.

Inline-level children for this rule are:

- `DisplayBoxBehavior::Inline`
- `DisplayBoxBehavior::InlineBlock`
- `DisplayBoxBehavior::ReplacedInline`
- `DisplayBoxBehavior::TextRun`

Block-level children for this rule are in-flow principal boxes with block-level
display behavior in the supported subset.

## Representation

Anonymous block boxes are represented as ordinary generated `BoxNode`s with:

- `BoxGenerationRole::Anonymous(AnonymousBoxKind::Block)`
- `BoxKind::Block`
- `DisplayBoxBehavior::Anonymous`
- `BoxSource::Anonymous { parent, kind: AnonymousBoxKind::Block }`
- no direct DOM node ID
- the parent styled node as a source anchor for inherited style and current
  downstream compatibility

The generated box has `display: block` metadata because it participates as a
block box. The source anchor remains separate from direct DOM identity, so
debug output can distinguish anonymous boxes from DOM-backed boxes.

## Geometry And Paint Integration

`LayoutBox` now carries both:

- `source`, the generated box source
- `node`, a temporary anchor `StyledNode` for bridge compatibility

Anonymous layout boxes are real layout participants. They no longer require a
direct `StyledNode` and no longer panic during `BoxTree` to `LayoutBox`
projection.

Anonymous boxes use the anchor style for inherited text/style data, but their
own box metrics are neutral in geometry and hit-testing. This prevents parent
margin and padding from being applied a second time. Paint also skips anonymous
box backgrounds and list markers. Children and inline content remain paintable.
Inline intrinsic measurement and token collection both skip positioned children
without clearing a pending collapsed separator. Trimming at the end of a run
and real in-flow boundaries still applies.

## Determinism

Anonymous boxes are inserted deterministically during child generation:

- `BoxId`s are assigned in dense preorder, including the positioned boxes that
  the Y6 registry visits in the same order.
- Child order is preserved.
- Each inline run receives exactly one anonymous block wrapper.
- Wrapped children and their generated wrapper carry reciprocal parent/child
  links, including positioned children routed into the wrapper.

`BoxTree::to_debug_snapshot()` exposes anonymous boxes with `source-id=none`,
the anchor source label, role `anonymous-block`, kind `block`, display `block`,
and behavior `anonymous`.

## Deferred Work

W4 intentionally does not implement:

- anonymous inline boxes
- anonymous table boxes
- independent marker boxes
- `display: contents`
- full CSS block-in-inline splitting
- a separate inherited-only anonymous computed style object
- retained identity for anonymous boxes across layout generations

Those must extend `BoxGenerationRole`, `AnonymousBoxKind`,
`DisplayBoxBehavior`, and regression snapshots deliberately.

## Regression Surface

The layout crate tests cover:

- mixed inline/block child runs generating anonymous block wrappers
- all-inline children not generating anonymous block wrappers
- all-block children not generating anonymous block wrappers
- deterministic parent/child links through anonymous wrappers
- `LayoutBox` projection accepting anonymous boxes as layout participants
- mixed runs with interleaved positioned children and retained Paint replay
- collapsed separators through positioned children and trimming at in-flow
  boundaries
