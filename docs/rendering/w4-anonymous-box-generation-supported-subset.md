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
  -> principal box candidates
  -> anonymous box normalization
  -> BoxTree
  -> LayoutBox geometry projection
```

## Supported Rule

Layout normalizes direct children of the document-element, ordinary block and
list-item boxes in the supported W4 subset. Each generated in-flow block child
ends the preceding inline segment. Subtree-suppressed sources are absent from
the child stream. Absolute and fixed children generate boxes in source order
and contribute no evidence to the segment or the container's flow categories.

An inline segment survives if it contains an authored inline-level box or
direct text with a character outside the current HTML-like collapse set.
Authored empty inline boxes, atomic inline-blocks and replaced inline boxes
qualify, including an image whose intrinsic inputs are unavailable. A segment
consisting entirely of empty or collapsible direct text contributes no text-run
boxes. All direct text nodes in a surviving segment keep their original
sources and order, including standalone separators and leading and trailing
text. DOM and styled-tree contents are preserved.

- Only effective inline content uses the container's own inline formatting
  context. Block-only and empty containers establish no inline formatting
  context.
- Mixed effective block and inline content gets one anonymous block per
  surviving segment. The wrapper opens at its first retained inline child
  and owns the segment's inline formatting context.
- Positioned children join an open wrapper and otherwise stay under the
  original container. This includes all positioned children in a discarded
  segment and those preceding the first retained inline child of a surviving
  segment. They never open or close a wrapper. The static wrapper leaves Y6
  positioned containing-block targets in force. List ordinals follow the
  original styled list parent and generated source order.
- Native atomic button labels still flatten generated descendant text for sizing
  and painting. Their subtrees use the legacy generation rule so a discarded
  text box cannot remove a label separator. A button rendered as an ordinary
  block uses the ordinary block rule.

### Collapsible text

The shared Layout predicate covers SPACE (U+0020), TAB (U+0009), LF (U+000A),
CR (U+000D), and FF (U+000C). Empty text also contributes no effective content
to a segment by itself. NBSP, other Unicode spaces such as EM SPACE, and VT
are outside this set. FF remains collapsible for compatibility with the
existing token and intrinsic collectors. CSS Text Level 3 normally requires
a visible glyph for FF in HTML. Ordinary HTML source CR and CRLF are
normalized by parsing, while a CR present in the DOM is handled by the
predicate.

[CSS 2.2 §9.2.1.1](https://www.w3.org/TR/CSS22/visuren.html#anonymous-block-level)
describes mixed-child grouping. [§9.2.2.1](https://www.w3.org/TR/CSS22/visuren.html#anonymous)
specifies that whitespace which collapses away generates no anonymous inline boxes. [CSS Text Level 3](https://www.w3.org/TR/css-text-3/#white-space-processing)
explains removal of all-collapsible anonymous blocks. Borrowser's existing
line-edge handling and authored whitespace modes are outside this structural
rule.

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
- Each surviving inline run in a mixed container receives exactly one wrapper.
- Wrapped children and their generated wrapper carry reciprocal parent/child
  links, including positioned children routed into the wrapper.

`BoxTree::to_debug_snapshot()` exposes anonymous boxes with `source-id=none`,
the anchor source label, role `anonymous-block`, kind `block`, display `block`,
and behavior `anonymous`. The wrapper's ordered child IDs link to each child's
source record. Discarded text and wrappers consume no IDs and have no generated
snapshot records. Retained Layout can reconstruct the projected geometry
through private ordinals and source anchors.

## Deferred Work

W4 intentionally does not implement:

- anonymous inline boxes
- anonymous table boxes
- independent marker boxes
- `display: contents`
- authored `white-space` modes and broader line-edge processing
- mixed block/inline interiors of ordinary inline-block boxes
- full CSS block-in-inline splitting
- a separate inherited-only anonymous computed style object
- retained identity for anonymous boxes across layout generations

Those must extend `BoxGenerationRole`, `AnonymousBoxKind`,
`DisplayBoxBehavior`, and regression snapshots deliberately.

## Regression Surface

Layout and Browser regression coverage includes:

- mixed inline/block child runs generating anonymous block wrappers
- all-inline children not generating anonymous block wrappers
- all-block children not generating anonymous block wrappers
- deterministic parent/child links through anonymous wrappers
- `LayoutBox` projection accepting anonymous boxes as layout participants
- mixed runs with interleaved positioned children and retained Paint replay
- omission of collapsible-only segments and preservation of standalone
  separators in surviving segments
- block sibling adjacency across indentation and native button label separators
- fresh and retained Browser frames as direct text changes participation
