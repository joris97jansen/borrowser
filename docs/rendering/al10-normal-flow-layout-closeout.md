# AL10 normal-flow layout closeout

[Milestone AL](https://github.com/joris97jansen/borrowser/milestone/98) completes
Borrowser's supported horizontal normal-flow foundation. It covers box
generation, block and inline formatting, and the geometry used to paint and
reuse a static page. [The AL architecture contract](al1-normal-flow-layout-contract.md)
defines the ownership and handoffs. The [feature gap tracker](../engine-feature-gap-tracker.md#layout)
records the remaining work for full CSS layout compatibility.

## From computed display to used geometry

CSS supplies computed styles and their impact on rendering. Layout's document
entry point builds a generated box tree, resolves geometry, and exposes the
result to Paint. The scope follows the box generation and normal-flow model in
[CSS 2.1 §§9.2 and 9.4](https://www.w3.org/TR/2011/REC-CSS2-20110607/visuren.html#box-gen),
the adjoining rules in
[§8.3.1](https://www.w3.org/TR/2011/REC-CSS2-20110607/box.html#collapsing-margins),
and the sizing and line-metric model in
[§§10.3, 10.6 and 10.8](https://www.w3.org/TR/2011/REC-CSS2-20110607/visudet.html#Computing_widths_and_margins).
CSS Display Level 3 describes the distinct outer roles and inner layout
models that inform the generated roles. [CSS Display 3 §2, June 2026 draft](https://www.w3.org/TR/2026/CRD-css-display-3-20260605/#the-display-properties)

- **Box generation and anonymous blocks.** Supported computed values map to
  block, ordinary inline, atomic inline-block, list-item, flex or suppressed
  roles. `display: none` suppresses the subtree. In supported block containers
  with mixed direct children, each surviving contiguous inline run gets a
  neutral anonymous block. It inherits text inputs through the parent and has
  no direct DOM identity.
  Suppressed children leave runs intact, and a run of only collapsible text
  contributes no box. A supported container with only effective inline
  children establishes its own inline context.
  [Display mapping](w3-display-to-box-generation-behavior.md) ·
  [Anonymous box generation](w4-anonymous-box-generation-supported-subset.md)
- **Block formatting and container layout.** Layout tracks context
  establishment and participation separately from containing-block identity.
  Ordinary blocks can share an outer context. Roots, non-replaced inline-blocks
  and supported overflow-establishing block boxes provide independent contexts
  for their contents. The same block placement pass visits in-flow blocks and
  anonymous wrappers in order against the parent's content geometry.
  [Block formatting](w6-block-formatting-context-foundations.md)
- **Box model and margins.** For ordinary blocks, the preferred auto content
  width fills the available width after used horizontal margins, borders and
  padding, floored at zero. Explicit and supported percentage widths resolve
  the preferred content width. Supported min/max-width constraints apply
  after either calculation. A supported percentage height
  uses a definite parent content height and falls back to auto content height
  with an indefinite basis. Layout exposes content, padding, border and
  signed-margin rectangles and derives supported overflow clips. Adjoining
  vertical margins merge at supported sibling, parent/child and empty-block
  connections. The largest positive and most negative contributions determine
  the advance. Borders, padding, generated inline content and independent
  contexts separate the relevant edges. Each margin rectangle still describes
  that box's own used margins. [Block geometry](w6-block-formatting-context-foundations.md#block-container-geometry) ·
  [Adjoining margin rules](y3-margin-collapsing-supported-subset.md) ·
  [Overflow policy](y4-overflow-semantics-supported-subset.md)
- **Inline formatting and items.** The host collects an ordered,
  source-associated sequence of text runs, collapsed spaces, paired inline
  boundaries, forced breaks and atomic inline boxes. Supported inline-blocks
  and replaced elements each occupy one outer position. An inline-block's
  descendants are laid out in its own scope. Intrinsic measurement and line
  construction share the normalized sequence.
  [Inline formatting and item collection](w7-inline-formatting-context-foundations.md#inline-item-collection)
- **Lines and fragments.** Layout uses measured advances to fit horizontal
  lines, wrapping at collapsed spaces and around atomics. HTML `br` forces a
  break. An overwide word or atomic stays whole. The line stack determines
  natural height. Each line records height, ascent, descent, baseline and
  break reason. Source-associated fragments carry separate advance and paint
  rectangles. Wrapped inline slices keep their opening and closing edges on
  the first and last slices respectively. Baselines use the current text
  metric approximation and atomics align at the bottom margin edge.
  [Line construction](w7-inline-formatting-context-foundations.md#line-construction) ·
  [Inline placement](w7-inline-formatting-context-foundations.md#inline-placement) ·
  [CSS Text 3 §§4.1 and 5, June 2026 draft](https://www.w3.org/TR/2026/CRD-css-text-3-20260608/#white-space-processing)
- **Replaced sizing.** Layout combines current AK natural dimensions and
  ratio, computed CSS and containing constraints. Pending and failed images
  use applicable sizing fallback inputs. Inline images contribute atomic
  advances and ascent, so they can wrap, increase line height and move
  subsequent blocks. A block image participates as a replaced leaf with its
  own used rectangle. [AK image sizing](../platform/ak7-image-replaced-element-sizing.md)

## Paint and retained frames

Paint consumes used rectangles and clips from Layout. Its inline path replays
Layout-owned placement from the formatting host's visual content rectangle.
Paint uses the resulting slice rectangles for backgrounds and solid border
edges, fragment baselines for underlines, and atomic content rectangles for
images. It owns paint order and drawing. The normal-flow rectangle remains
the basis for sibling placement when supported relative positioning moves a
host visually. [Layout-to-Paint handoff](al1-normal-flow-layout-contract.md#handoffs) ·
[Paint order](aa7-deterministic-paint-ordering-layering-rules.md) ·
[AN4 relative positioning](an4-relative-positioning.md)

Browser owns dirty state, the retained artifact lifetime and work planning.
Layout materializes compatible retained box geometry against the current
styled tree. A paint-only recolor can reuse the geometry and replay the line
projection with current styles. Line boxes and fragments are frame-local.
Width or intrinsic size changes that affect Layout require new geometry.
Incompatible or failed materialization also takes the relayout path. A no-op
frame can reuse retained Paint and skip line replay.
[Retained Layout](ac6-retained-layout-artifact-foundation.md) ·
[Browser reuse](ac10-retained-rendering-runtime-closeout.md)

## Regression evidence

Layout snapshots are internal contracts. With equivalent geometry inputs and
the same measurer, fresh and materialized output preserve the relevant tree,
item and fragment order and geometry. Generated IDs are frame-local.

| Layout snapshot | Evidence |
| --- | --- |
| `BoxTree::to_debug_snapshot` and `LayoutPhaseOutput::to_debug_snapshot` | Source and anonymous box identity, block and inline context membership, and, for phase output, used geometry and clips. [Box tree tests](../../crates/layout/src/box_tree/tests/debug.rs) · [Layout projection tests](../../crates/layout/src/box_tree/tests/projection.rs) |
| `to_sizing_debug_snapshot` and `to_advanced_flow_debug_snapshot` | Used-size inputs and decisions, block and content geometry, and the sibling, parent/child and through margin placement evidence. [Sizing snapshots](x9-deterministic-sizing-debug-regressions.md) · [Margin tests](../../crates/layout/src/box_tree/tests/margins.rs) |
| `to_inline_items_debug_snapshot` and `to_inline_lines_debug_snapshot` | Ordered source-associated items, line metrics and break reasons, slice edges, and text and atomic fragment rectangles and baselines. [Inline item tests](../../crates/layout/src/box_tree/tests/inline_items.rs) · [Line and fragment tests](../../crates/layout/src/box_tree/tests/inline_lines.rs) |
| `to_image_sizing_debug_snapshot` | Used sizing bases, fallback and constraints for replaced images. [Image sizing tests](../../crates/layout/src/box_tree/tests/image_sizing.rs) |

AG checks the selected observations from the production frame against
authored expectations. Its shared Layout projection uses direct DOM boxes
and exact border-box edges in CSS pixels. [AG projection contract](../conformance/ag5-phase-comparison-projections.md)

| AG case | What the projection checks |
| --- | --- |
| [`layout/normal-block-flow`](../../crates/conformance/fixtures/layout-normal-block-flow.fixture.json) | Block border boxes with padding and borders, nested percentage dimensions, auto width and indefinite-height fallback. |
| [`layout/margin-collapse`](../../crates/conformance/fixtures/layout-margin-collapse.fixture.json) | Border boxes from adjoining sibling, parent/child and through-empty-block margins, including mixed signs. |
| [`layout/normal-inline-flow`](../../crates/conformance/fixtures/layout-normal-inline-flow.fixture.json) | A mixed-flow host contains a wrapped anonymous run of text and sized images. The shared projection checks the fixed host and the two blocks before the run, the inline's computed background color and a canvas sample outside the host. |

The production [AG regression](../../crates/conformance/src/projection/tests.rs)
replays all three fixtures. Borrowser-specific line and slice geometry is
covered by [Layout and Paint snapshots](../../crates/gfx/src/paint/debug.rs).
The [Browser regression](../../crates/browser/src/tab/tests/rendering.rs)
reuses the mixed-flow fixture to assert immediate backgrounds, image
rectangles and the following block across recoloring, rewrapping and no-op
reuse. Those assertions cover geometry beyond AG's shared projection.

## Limits and extension points

- **AM** can extend the inline item and measurement handoff with font
  selection and fallback, shaping, bidi runs, Unicode line breaking and
  font-derived metrics. Layout still owns line fitting, alignment and
  fragment placement. Authored whitespace modes, `line-height` and
  `vertical-align` remain open. [AM text and typography contract](am1-text-fonts-line-breaking-and-typography-contract.md)
- **AN** can extend containing-block references, block placement, margin
  separation and fragment output for absolute/fixed/sticky positioning,
  floats and clearance, and fragmentation and pagination. General writing
  modes and logical-axis remapping also remain open. [AN placement contract](an1-positioning-floats-fragmentation-contract.md)
- **AO** can add grid, table and multi-column contexts and broaden flexbox
  using the generated roles, used-size inputs and child formatting contexts.
  General block-in-inline fix-up, `display: contents`, standalone `flow-root`
  and cases beyond the current box-model sizing rules remain gaps.
  [AO advanced layout milestone](https://github.com/joris97jansen/borrowser/milestone/101)
- **AP** can build on ordered fragments and overflow clips for richer inline
  backgrounds, borders, outlines and decoration. Full inline decoration
  propagation and overflow remain open. Broader replaced-element sizing
  remains a Layout gap at the existing AK handoff, alongside future object
  painting in Paint. [AP paint fidelity milestone](https://github.com/joris97jansen/borrowser/milestone/102)
- **AQ** can extend the environment that drives CSS media evaluation and
  Layout's viewport and page constraints. Browser coordinates invalidation
  when those inputs change. [AQ responsive rendering contract](aq1-responsive-rendering-contract.md)
- **AV** can consume semantic Paint output for display lists, compositor
  layers and damage tracking while preserving Layout's geometry authority and
  Browser's invalidation and retention duties.
  [AV compositor milestone](https://github.com/joris97jansen/borrowser/milestone/108)
