# W3: Display-To-Box Generation Behavior

Last updated: 2026-12-25

Status: implemented display-to-box generation contract for Milestone W issue 3

This document defines how Borrowser maps computed `display` values into
generated layout boxes for the current supported subset.

Related code:
- `crates/layout/src/box_tree/display.rs`
- `crates/layout/src/lib.rs`
- `crates/css/src/values.rs`
- `crates/css/src/computed/style.rs`

Related documents:
- `docs/rendering/w1-box-tree-layout-model-contract.md`
- `docs/rendering/w2-structured-box-tree-data-structures.md`
- `docs/rendering/w4-anonymous-box-generation-supported-subset.md`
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

W2 introduced `BoxTree` as the generated layout-owned structure. W3 makes the
first step of box generation explicit:

```text
StyledNode + computed display and position + source role
  -> DisplayBoxGeneration decision
  -> principal box candidate or subtree suppression
```

CSS owns parsing, cascade and computation. Layout classifies the typed result
before geometry runs. Subtree suppression removes that source from the generated
child stream. A principal candidate supplies the source role and parent-flow
category for that stream. The builder uses the same direct-child classification
for anonymous block wrapping and direct inline-context establishment. In the
[W4 subset](w4-anonymous-box-generation-supported-subset.md), a direct text
candidate can be omitted from emission when its entire segment collapses away.
The text source still exists in the DOM and styled tree and still classifies as
a text-run candidate.

## Supported Display Behavior

The current supported computed `display` values are:

- `block`
- `inline`
- `inline-block`
- `list-item`
- `flex` and `inline-flex` in the [AO3 subset](ao3-flex-formatting-inputs.md)
- `grid` and `inline-grid` in the [AO5 subset](ao5-grid-placement.md)
- `none`

The current principal-box mapping is:

| source / computed display | generation behavior | generated `BoxKind` |
| --- | --- | --- |
| document root | principal document-root box | `Block` |
| document element | principal document-element box | `Block` |
| text run | principal text-run box | `Block` in the current geometry bridge |
| ordinary element, `display: block` | principal block box | `Block` |
| ordinary element, `display: inline` | principal inline box | `Inline` |
| ordinary element, `display: inline-block` | principal inline-block box | `InlineBlock` |
| ordinary element, `display: list-item` | principal list-item block box | `Block` plus list marker metadata when applicable |
| ordinary element, `display: flex` | principal flex container | `Block` |
| ordinary element, `display: inline-flex` | principal flex container | `InlineBlock` |
| non-replaced element, `display: grid` | principal grid container | `Block` |
| non-replaced element, `display: inline-grid` | principal grid container | `InlineBlock` |
| replaced ordinary element, inline-level display | principal replaced inline box | `ReplacedInline` |
| element, `display: none` | no box, suppress subtree | none |
| comment node | no box | none |

Block and inline are the outer categories for ordinary flow. Inline-block is
atomic inline flow-root in the supported subset. List-item keeps block flow and
marker metadata. The document-element bridge retains its block outer role.
[AO2](../css/ao2-advanced-layout-properties.md) documents advanced display
blockification and [AO5](ao5-grid-placement.md) describes Grid item generation.

`DisplayBoxBehavior` records the semantic display-driven behavior separately
from `BoxKind`, because multiple behaviors can currently project into the same
geometry kind. For example, `display: block`, `display: list-item`, document
root, document element, and text runs all project to `BoxKind::Block` today,
but they are not the same box-generation behavior.

## Principal Box Contract

Every generated DOM-backed `BoxNode` has one principal box decision represented
by `PrincipalBox` metadata:

- `BoxGenerationRole`
- `BoxKind`
- `DisplayBoxBehavior`
- `PositioningScheme` from computed position for element principals

Text runs keep their styled source and inherited typography. Their layout
positioning scheme is static, so direct text participates in its enclosing
inline formatting context even inside an absolute or fixed element.

Principal-box generation is deterministic for a fixed styled tree and layout
environment. `display: none` and comments produce `SuppressSubtree` decisions
instead of principal boxes. A directly supplied suppressed root returns a
source-free structural `EmptyRoot` to satisfy the non-optional Layout API.
It uses CSS initial style, available width and zero content height. It has no
direct source, painting, or hit target. Retained Layout can reconstruct it
without a styled-node lookup. Structural and geometry snapshots label it
`empty-root`. A generated document root keeps its normal role even if its
document element is suppressed.

AE10 adds `ParserCreatedTemplateHost` as a typed non-rendering suppression
reason. Layout recognizes the parser-created association, not the element name,
and suppresses the host subtree before principal-box generation. Template
contents are absent from the active styled tree because ordinary traversal does
not cross the association. This is a narrow engine boundary, not a general UA
stylesheet implementation; Paint needs no template rule because no artifact is
produced.

## Unsupported And Deferred Display Values

Unsupported CSS display keywords are not represented as deferred layout modes
inside `BoxTree`. CSS rejects the unsupported declaration. Cascade and defaulting
then supply the prior supported winner or the effective default for the element.
For deferred `contents`, generation follows that effective value, with no
descendant promotion.

The layout contract is intentionally exhaustive over `css::Display`. Adding a
new `Display` variant must update `DisplayBoxGeneration`,
`DisplayBoxBehavior`, tests, and this document. Layout must not silently route
new display modes through the current block fallback.

Deferred future display modes include:

- flow-root
- table and table-internal display values
- ruby
- contents
- multi-keyword outer/inner display decomposition

Those must be introduced as explicit box-generation behavior, not as ad hoc
fallbacks in geometry code.

## Regression Surface

The layout crate tests cover:

- nested `block` and `inline` mappings through computed style
- existing `inline-block`, `list-item`, `flex`, and `none` mappings
- replaced inline-level box generation
- principal-box behavior metadata
- comment suppression
- context-based document-element role assignment
- unsupported display keyword fallback before layout
- deterministic `BoxTree::to_debug_snapshot()` output from independently
  regenerated trees, including display-behavior and source labels

AE11 applies one namespace policy before display classification. HTML elements
continue through ordinary display/replaced-element logic. SVG and MathML roots
currently return `SuppressSubtree(UnsupportedForeignNamespace(namespace))`;
their complete styled descendants are skipped for box generation, including
HTML integration-point descendants. Paint cannot independently inspect DOM
local names to recreate or bypass this decision.
