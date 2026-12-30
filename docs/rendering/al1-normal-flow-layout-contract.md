# AL1 normal-flow layout architecture

## Scope

Milestone AL defines normal-flow block and inline layout from the styled
document through the geometry Paint consumes. This contract builds on the
[W box-tree model](w1-box-tree-layout-model-contract.md),
[X sizing model](x1-sizing-architecture-flow-correctness-contract.md), and
[Y flow model](y1-advanced-flow-layout-architecture-contract.md). AL1 establishes
the boundaries for subsequent AL work. The baseline below describes the
supported subset, and the extension points describe where later work belongs.

- **Box generation.** Layout maps supported computed display values to box
  roles in document order. A five-child sequence of inline, text, block,
  inline, and inline produces two anonymous block wrappers around the inline
  runs, with the block between them. W4 omits collapsible text standing alone
  in a segment and preserves it in surviving runs. Suppressed children produce
  no boxes and do not split runs. An effective inline-only child set uses the
  container's own inline context where supported. Anonymous wrappers have no
  direct DOM identity, use the parent as an inherited-style anchor, and have
  neutral box metrics.
  [Display mapping](w3-display-to-box-generation-behavior.md) ·
  [Anonymous box generation](w4-anonymous-box-generation-supported-subset.md)
- **Block flow.** Layout assigns containing blocks and formatting contexts
  separately, resolves used dimensions from computed values and available
  constraints, and places in-flow block siblings along the block axis.
  Ordinary block participants can share a block formatting context.
  AL4 uses the parent content box as the direct block child's containing
  geometry. A definite authored content height supplies the percentage
  height basis, while an indefinite height uses the auto-content fallback.
  Establishing an independent context is a separate decision based on the
  generated box's role and supported overflow policy. [Containing blocks](w5-containing-block-relationships.md) ·
  [Block formatting](w6-block-formatting-context-foundations.md)
- **Inline flow.** Layout collects text and inline participants in the
  owning context as an ordered stream of source-associated items. It
  normalizes supported whitespace before measurement, line breaking, and
  fragment placement. Inline-blocks and supported inline replaced elements each occupy
  one atomic position in the outer line. The inline-block's contents are
  laid out in its own scope. [Inline formatting](w7-inline-formatting-context-foundations.md)
- **Margins and overflow.** Margins affect placement outside the border box.
  Layout groups adjoining vertical margins of in-flow block siblings,
  eligible parent and child edges, and supported empty blocks. A collapsed
  set adds its largest positive margin to its most negative margin, with
  zero for an absent sign. Layout derives formatting-context effects and
  clip metadata from computed overflow policy and used geometry. Clipping
  preserves the resolved box size.
  [Adjoining margin collapse](y3-margin-collapsing-supported-subset.md) ·
  [Overflow policy](y4-overflow-semantics-supported-subset.md)

## Ownership

| Subsystem | Authority |
| --- | --- |
| HTML/DOM | Supplies document structure, node identity and order, text, and element and attribute facts. Layout determines the generated structure and participation. |
| CSS | Owns parsing, cascade, inheritance, property semantics, computed values including display and overflow, and classification of style invalidation impact. Typed values that need a layout basis remain inputs to used-value resolution. |
| Layout | Builds the layout box tree from styled document input. Owns anonymous box generation, containing blocks, block and inline formatting contexts, normal-flow placement and used geometry, line boxes and fragments, margin collapse, replaced-element sizing and presentation, overflow and clip metadata, and deterministic layout debug output. Builds and materializes retained layout geometry. |
| Browser/runtime | Coordinates document and resource inputs, retained layout artifact lifetime and compatibility keys, dirty state, invalidation, work planning, and cross-phase debug evidence. Schedules Layout when its inputs change or reuse cannot be established. Layout determines the resulting geometry. |
| Paint | Consumes final rectangles, fragment positions, line-box information, and overflow and clip metadata along with computed paint values and applicable image draw input. Owns painting order and draw output. |

## Vocabulary

| Term | Meaning in Borrowser |
| --- | --- |
| DOM node | A document-tree object carrying structure, identity, and node-kind-specific data. A node may generate zero or more layout outputs. |
| Styled node | A document node used with the computed style applicable to it through the style-to-layout handoff. Its tree relationship follows the document input. |
| Layout box | A Layout-owned participant generated from the styled document or synthesized by Layout. It has a source relationship and a formatting role, and acquires used geometry during layout. |
| Anonymous layout box | A synthesized layout box that supplies structure required by formatting, such as a block wrapper for a contiguous inline run. Its source records its relationship to the generating parent. |
| Block formatting context | A scope that governs block-flow placement and margin interactions. A box can participate in an outer context while establishing a separate inner context. |
| Inline formatting context | A scope that collects and places inline content into successive lines within available inline space. |
| Inline item | An ordered entry in a formatting context before measurement, such as a text run, space, style boundary, or atomic box. |
| Line box | The Layout-owned region for one line in an inline formatting context, with the position and metrics that govern the placement of that line's contents. |
| Fragment | A placed piece of layout content, such as the portion of a text run on one line or the placement of an atomic inline item. An inline box can contribute pieces to several lines. |
| Paint input | The semantic handoff of current layout output to Paint, including the geometry and metadata used for drawing. Backend execution parameters travel separately. |

## Handoffs

**Style to Layout.** Layout consumes the styled document and canonical computed
values. CSS computes display and inherits applicable text values. Layout
maps display to box generation and establishes or assigns contexts from the
resulting structure. Layout resolves basis-dependent sizes using containing
sizes, available space, and intrinsic inputs. A CSS change that can affect
these inputs carries CSS-owned impact information to runtime.
[Computed style authority](../css/af8-computed-style-document-artifact-contract.md)

**AK image resources to Layout.** The AK contract supplies provenance for
the current image association, availability, applicable natural dimensions
and ratio, and independent fallback inputs. The natural dimensions account
for selected density, so a shared decoded artifact may yield different
dimensions in CSS pixels. HTML supplies raw authored attributes, and CSS
owns their use as supported presentational hints through the cascade. Layout
combines winning computed values, current intrinsic or applicable fallback
inputs, and containing constraints to determine the used box size. It also
prepares layout-facing presentation such as applicable alternative text. An
unavailable image supplies no natural size from a failed candidate, and
fallback data cannot restore a sizing hint that lost the cascade.

The approved base uses the transitional bridge documented in AK1. The
inline replaced path consumes available decoded intrinsic input or uses a
DOM-attribute fallback, with the existing default-size helper when dimensions
and ratio are unavailable. Density-corrected metadata and CSS-owned
presentational hints describe the AK contract direction. Future AL work
consumes that handoff as its inputs become available.
[AK intrinsic metadata and handoff](../platform/ak1-image-media-resource-loading-contract.md#6-intrinsic-metadata-and-layoutpaint-handoffs)

**Runtime to Layout.** Browser/runtime combines CSS impact with document,
viewport, and resource changes to decide what work to schedule. An image
update that changes a sizing input, including a transition to available
natural dimensions, must invalidate any retained geometry that depends on
the previous input. Layout resolves the new geometry, including affected
line placement and following block flow. Runtime can reuse a compatible
layout artifact for paint-only work when its key and dirty state permit it.
Failed materialization takes the conservative relayout path. Retained
geometry uses owned data and attaches to current-frame sources through
Layout's materialization contract.
[Retained layout](ac6-retained-layout-artifact-foundation.md) ·
[Runtime reuse and planning](ac10-retained-rendering-runtime-closeout.md)

**Layout to Paint.** `LayoutPhaseOutput` exposes the box tree with used
rectangles, formatting metadata, and overflow policy. During inline height
refinement Layout uses the line engine to measure the line stack. Paint calls
`layout_inline_paint_fragments` to project the same Layout-owned lines from the
formatting host's visual content rectangle. A relatively positioned host
moves its line output and clip together while its normal-flow placement
continues to determine sibling geometry. The fragment contract supplies baselines
and distinct advance and paint rectangles for text, ordinary inline slices
and atomic inlines. Paint emits a decorated slice's background and solid
borders before its descendants in that line, using its opening and closing
edges. Block and flex placements use their own used rectangles. Each inline
image uses its atomic fragment rectangle and AK's resolved image sizing.
Paint applies the supplied clip, current computed paint values and eligible
image draw input. [Relative positioning](an4-relative-positioning.md)

On retained layout reuse, materialization rebinds the formatting tree and
its used geometry to current styles. Paint-only work can replay the lines
with current colors and decoration visibility when the frame plan permits
layout reuse. A no-op frame reuses the
retained paint artifact as well, so it needs no line replay. Width, sizing,
and font changes still follow CSS's impact classification and Browser's
retained layout invalidation policy.
[AL7 document line construction](w7-inline-formatting-context-foundations.md#line-construction) ·
[AL8 inline placement](w7-inline-formatting-context-foundations.md#inline-placement) ·
[Semantic paint input](aa1-paint-model-architecture-ordering-contracts.md#layout-to-paint-handoff)

## Exclusions and extension points

AL1 adds the architecture contract only. AL normal-flow scope excludes floats,
absolute/fixed/sticky positioning, fragmentation, pagination, grid, tables,
broad flexbox expansion, multi-column layout, writing modes, bidi, and
advanced text shaping. Existing contracts for other supported modes continue
to govern those modes.

- Extend box roles, establishment and participation metadata, and
  containing-block relationships in Layout for new formatting modes and
  out-of-flow features.
- Extend the block-flow placement model for additional adjoining-margin
  cases with explicit separation rules. Keep this policy with Layout's
  formatting-context and sizing decisions.
- Extend inline measurement, breaking, and fragment data at the inline
  formatting boundary. Writing modes, bidi, advanced shaping, and future
  fragmentainer layout can evolve the relevant constraints and outputs there.
  Inline pieces produced by wrapping already fit the fragment vocabulary.
- Extend replaced sizing through the AK resource input and the existing
  Layout sizing model. Evolve the semantic Paint input when new geometry or
  clip data must cross that boundary.

## Evidence

For the same ordered document, computed styles, viewport and other layout
constraints, text measurement, and replaced-element inputs, Layout must
produce the same semantic box order, context assignments, and geometry.
Layout debug output follows stable tree and fragment order and records
source relationships, context roles, geometry, and overflow metadata where
exposed. Extend the layout-owned surfaces when a new decision needs evidence,
including the adjoining margin set or the boundary that prevented collapse.
Keep memory addresses, backend handles, and event arrival order out of
semantic snapshots. Browser/runtime coordinates observation and records
work and reuse separately. Debug snapshots are internal regression
contracts and have no authority over rendering.

The AG catalogue checks block sizing in `layout/normal-block-flow` and
adjoining margins in `layout/margin-collapse`. `layout/normal-inline-flow`
contains a wrapped anonymous run of text and two explicitly sized images
between blocks. Its common projection checks the fixed-size host, the two
blocks before the run, the inline's computed background color, and a guarded
canvas sample clear of the host. The positions of the selected blocks are
independent of each engine's line inset and font metrics.

The Browser runtime test uses those same fixture bytes to check immediate
slice backgrounds, image rectangles and the following block fill across
recoloring, rewrap and no-op reuse. The first two blocks contribute 8px,
a collapsed 6px gap and 4px. In Borrowser the anonymous run adds 8px of line
inset and two lines of 24px image ascent plus 3px text descent. The following
block starts at y=80px and moves to y=53px after the run fits on one line.
GFX's exact line and paint operation snapshots cover the anonymous host,
line baselines, slice rectangles, one-sided continuation edges, text,
clipping and later block paint. The line snapshot records flow coordinates
and the paint snapshot records the relative host's visual coordinates.

Use these existing evidence surfaces when extending the contract:

| Boundary or invariant | Evidence |
| --- | --- |
| Computed display drives generation, with deterministic anonymous wrapping and context assignment | [Display tests](../../crates/layout/src/box_tree/tests/display.rs), [anonymous box tests](../../crates/layout/src/box_tree/tests/anonymous.rs), and [formatting tests](../../crates/layout/src/box_tree/tests/formatting.rs). |
| Layout collects normalized inline items with stable box and source identities | [Inline item tests](../../crates/layout/src/box_tree/tests/inline_items.rs). |
| Layout owns line placement, used sizes, and block-flow effects | [Inline tests](../../crates/layout/src/inline/tests.rs), [geometry projection tests](../../crates/layout/src/box_tree/tests/projection.rs), and [sizing snapshots](x9-deterministic-sizing-debug-regressions.md). |
| Paint applies the clip supplied by Layout | [AA6 clip behavior and regression coverage](aa6-overflow-clipping-paint-behavior.md). |
| Runtime coordinates work and retained artifact reuse using phase inputs and outputs | [Browser rendering contract tests](../../crates/browser/src/rendering/tests/contracts.rs), [work-plan tests](../../crates/browser/src/rendering/tests/work_plan.rs), and [retained-state tests](../../crates/browser/src/rendering/tests/runtime_state.rs). |
| Debug output preserves stable structure and the layout-to-paint boundary | [Box tree debug tests](../../crates/layout/src/box_tree/tests/debug.rs) and [phase boundary tests](../../crates/browser/src/rendering/tests/phase_boundaries.rs). |

For review, trace a mixed block/inline container from computed display to
anonymous wrapping, contexts, and line placement. Trace a late image size
through AK input, runtime invalidation, Layout's used geometry, and Paint
consumption. Any future change that assigns those normal-flow decisions to
CSS, Paint, or Browser/runtime violates the ownership contract above. New
behavior requires deterministic evidence at the owning boundary.
