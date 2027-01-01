# AO12 advanced layout systems closeout

Milestone AO completes the static layout foundations for Flexbox, Grid,
Tables and Multi-Column. Each system has its own Layout-owned formatting
algorithm and deterministic regression evidence. Full CSS layout
compatibility remains open.
[Milestone AO](https://github.com/joris97jansen/borrowser/milestone/101) ·
[AO1 ownership contract](ao1-advanced-layout-formatting-system-contracts.md) ·
[Remaining gaps](../engine-feature-gap-tracker.md#advanced-layout-systems)

## Computed CSS inputs

CSS owns property validation, shorthand expansion, cascade, computed
defaults, blockification and invalidation impact. Its typed outputs cover
advanced display roles, flex factors and basis, item order, alignment and gaps,
Grid track lists and placement, table layout mode and inherited table
properties, and column dimensions, fill and rules. Layout resolves values
that need a sizing basis, such as percentages and fractions. Parsed values
can have narrower execution support. For example, Grid can parse a named
area reference or `dense` while placement uses its documented auto or sparse
fallback. Tables accept `border-collapse: collapse` and use separated
geometry in this subset.
[AO2 CSS inputs](../css/ao2-advanced-layout-properties.md) ·
[AN2 placement and break inputs](../css/an2-placement-property-inputs.md)

## Supported formatting systems

| System | Supported behavior | Remaining compatibility work |
| --- | --- | --- |
| Flexbox | Block and atomic inline containers, anonymous text items, stable order, all four directions and three wrap modes, axis-specific gaps, per-line grow and weighted shrink, and scoped packing, alignment and stretch. | Content-based automatic minimums, baseline sharing, auto margins, full percentage definiteness and intrinsic sizing, additional writing modes and continuation. [AO3 collection](ao3-flex-formatting-inputs.md) · [AO4 sizing and alignment](ao4-flex-sizing-and-alignment.md) |
| Grid | Block and atomic inline containers, numeric lines and spans, sparse row or column auto-placement, explicit and implicit tracks, scoped fixed, fractional and intrinsic track sizing, gaps and alignment within used areas. | Named lines and areas in placement, dense packing, automatic repeats, subgrid, masonry, full spanning redistribution, baseline sharing, auto margins and additional writing modes. [AO5 placement](ao5-grid-placement.md) · [AO6 sizing and alignment](ao6-grid-sizing.md) |
| Tables | HTML table display defaults and CSS table roles feed wrappers, grids, row and column groups, rows, columns, cells and captions. Layout repairs anonymous boxes, assigns slots and spans, uses fixed sizing with a resolvable width or the scoped auto algorithm, and places captions and cells with separated border spacing. | Complete auto sizing, collapsed-border geometry and conflict resolution, layered backgrounds, `empty-cells`, percentage heights and table-specific positioning and fragmentation. [AO7 formatting tree](ao7-table-formatting-tree.md) · [AO8 sizing and placement](ao8-table-layout.md) |
| Multi-Column | Eligible block containers flow whole direct blocks or direct lines into one horizontal column row. Used widths and gaps, bounded balancing, sequential fill, supported forced column breaks and inline overflow columns produce column fragments. | Breaks inside child blocks, spanners, break propagation and avoidance, widows and orphans, column-aware floats, intrinsic contributions and continuation across page areas. [AO9 column layout](ao9-multi-column-layout.md) |

These are the engine subsets of CSS Flexbox Level 1 §§4–9, CSS Grid Level 1
§§5–11, CSS 2.2 §§17.2–17.6 and CSS Multi-Column Level 1 §§2–8. The
implementation contracts above record the sizing and placement limits.
[Flexbox, October 2025](https://www.w3.org/TR/2025/CRD-css-flexbox-1-20251014/#flex-items) ·
[Grid, March 2025](https://www.w3.org/TR/2025/CRD-css-grid-1-20250326/#grid-containers) ·
[CSS 2.2 tables](https://www.w3.org/TR/CSS22/tables.html) ·
[Multi-Column, May 2024](https://www.w3.org/TR/2024/CR-css-multicol-1-20240516/#the-multi-column-model)

## Shared sizing, positioning and fragments

Layout reuses AM text measurement and AK replaced-image sizes and ratios.
Flex bases can use those contributions, Grid sizes columns before measuring
width-dependent rows, and auto tables derive track contributions from cells.
Multi-Column measures text and replaced content against the used column
width. The final item, cell or column geometry provides the basis for the
supported descendant sizing.
[AO10 sizing integration](ao10-advanced-layout-integration.md)

Flex and Grid exclude absolute and fixed children from in-flow item layout
and use the shared AN positioned-box pass. Flex-specific static alignment,
absolute Grid area references and table-specific containing blocks remain
deferred. Direct Flex and Grid items have no float placement effect. Nested
block flows handle their own floats. A float that shares Multi-Column flow
selects continuous layout. Flex, Grid and Tables expose continuous fragments.
Multi-Column projects used columns, source block IDs or line ranges, and
break decisions through the AN fragmentation output. Complete fragmentation
and paged media remain open beyond these columns and the existing AQ
single-page print subset.
[AN containing blocks and fragments](an10-positioning-floats-fragmentation-closeout.md) ·
[CSS Fragmentation Level 3 §§2–5, December 2018](https://www.w3.org/TR/2018/CR-css-break-3-20181204/#fragmentation-model) ·
[AQ print output](aq9-single-page-print-output.md)

## Paint and retained frames

Paint consumes final rectangles, line fragments, clips and Layout's
order-modified traversal. Flex and Grid geometry can reverse or overlap
while Paint uses computed order and source-order ties, including ties
within a stacking slot. Integer `z-index` on static items can establish
stacking contexts. The supported separated table decorations use the grid
and part rectangles, and solid column rules paint between populated columns
inside the contents clip.
[AO11 paint handoff](ao11-advanced-layout-paint.md)

Browser schedules Layout and Paint from CSS impact and changes to layout
inputs, text measurement or replaced metadata. Tests exercise geometry
updates, table span changes, equal-geometry Grid order changes and late
image dimensions. A paint-only column-rule change uses current appearance
with retained column placement and rebuilds Paint. A clean compatible frame
can reuse both artifacts.
[AO10 retained integration](ao10-advanced-layout-integration.md) ·
[AC6 Layout reuse](ac6-retained-layout-artifact-foundation.md) ·
[AC7 Paint reuse](ac7-retained-paint-artifact-reuse-repaint-planning.md)

## AG fixtures and internal snapshots

The AG catalogue checks selected border-box rectangles against stored
expectations. Run any fixture by exact ID with
`cargo run -p borrowser-conformance --locked -- <fixture-id>`.
The shared projection observes geometry. Order, stacking, overflow clips,
rule drawing and frame reuse have separate internal Browser assertions.
[AG5 comparison contract](../conformance/ag5-phase-comparison-projections.md) ·
[Conformance entry points](../../crates/conformance/README.md#ao11-advanced-layout-fixtures)

| Fixture | AG geometry | Input and expectation |
| --- | --- | --- |
| [`layout/grid-sizing`](../../crates/conformance/fixtures/layout-grid-sizing.fixture.json) | Fixed and fractional tracks with a gutter and a vertically centered item in the second column. | [HTML](../../crates/conformance/fixtures/layout-grid-sizing.html) · [Expected](../../crates/conformance/fixtures/layout-grid-sizing.expected.json) |
| [`layout/advanced-flex`](../../crates/conformance/fixtures/advanced-layout/flex.fixture.json) | Reverse row, ordered items with a source-order tie, and an image at its used size. | [HTML](../../crates/conformance/fixtures/advanced-layout/flex.html) · [Expected](../../crates/conformance/fixtures/advanced-layout/flex.expected.json) |
| [`layout/advanced-grid`](../../crates/conformance/fixtures/advanced-layout/grid.fixture.json) | Explicit tracks and overlapping items sharing one area. | [HTML](../../crates/conformance/fixtures/advanced-layout/grid.html) · [Expected](../../crates/conformance/fixtures/advanced-layout/grid.expected.json) |
| [`layout/advanced-table`](../../crates/conformance/fixtures/advanced-layout/table.fixture.json) | Caption, row and cell geometry in fixed layout with separated spacing. | [HTML](../../crates/conformance/fixtures/advanced-layout/table.html) · [Expected](../../crates/conformance/fixtures/advanced-layout/table.expected.json) |
| [`layout/advanced-multicol`](../../crates/conformance/fixtures/advanced-layout/multicol.fixture.json) | Sequential fill into two columns and a third overflow column. | [HTML](../../crates/conformance/fixtures/advanced-layout/multicol.html) · [Expected](../../crates/conformance/fixtures/advanced-layout/multicol.expected.json) |

Internal Layout snapshots expose Flex item bases, lines and used positions,
Grid logical areas, contributions and used tracks, and table roles, slot
ranges, track widths and caption geometry. The Layout phase and fragmentation
snapshots expose column flow mode, used fragmentainers, sources, break reasons
and rule rectangles. Containing-block and absolute-positioning diagnostics
show the selected references. The AO11 Browser tests reuse the four advanced
fixture inputs and compare fresh and materialized retained Layout and Paint
snapshots, including Paint input, order, stacking and operations. Runtime
tests additionally check retained work plans and immediate-frame output.
[AO11 snapshot tests](../../crates/browser/src/rendering/tests/ao11.rs) ·
[Retained frame tests](../../crates/browser/src/tab/tests/rendering/advanced_layout.rs)

## Extension points

- **AP paint fidelity** can extend Paint's consumers of table parts,
  column rules and fragment clips to handle table background layers,
  more rule styles and fuller stacking order. Collapsed border conflict
  resolution needs Layout geometry before Paint draws it.
  [Milestone AP](https://github.com/joris97jansen/borrowser/milestone/102)
- **AQ responsive rendering and media queries** can feed updated computed
  styles and viewport constraints into the same formatting algorithms.
  Further print work can supply page fragmentainers and continuation.
  [AQ closeout](aq10-responsive-print-closeout.md)
- **AR forms and native interaction** can use generated item boxes, source
  identity and final geometry for native controls, focus and hit testing.
  Order-modified pointer traversal and overflow hit testing need explicit
  interaction rules.
  [AR forms and input contract](../platform/ar1-forms-inputs-focus-native-interaction-contract.md)
- **AV compositor and display-list architecture** can use Paint's semantic
  order, stacking slots and clips to build retained display lists and damage
  tracking keyed to compatible frame artifacts.
  [Milestone AV](https://github.com/joris97jansen/borrowser/milestone/108)
- **Compatibility hardening** can add focused conformance cases for the
  deferred Flexbox, Grid, Table and Multi-Column behavior. Container queries
  and layout containment need explicit Layout dependencies and invalidation.
  CSS regions, browser-specific layout quirks and dynamic JavaScript-driven
  layout mutation remain open.
  [Feature gap tracker](../engine-feature-gap-tracker.md#advanced-layout-systems)
