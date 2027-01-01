# AO1 advanced layout architecture and formatting-system contracts

[Milestone AO](https://github.com/joris97jansen/borrowser/milestone/101) defines
the Flexbox, Grid, Table and Multi-Column foundations for static documents.
[AO1](https://github.com/joris97jansen/borrowser/issues/1182) sets the contract
for those systems. At AO1, existing advanced layout support consists of the
[Milestone Z Flexbox subset](z8-flex-layout-invariants-extension-points.md).
The behavior described for AO below is the implementation target.

## Phase ownership

| Phase | Responsibility |
| --- | --- |
| CSS | Parse and validate advanced layout properties, expand shorthands into longhands, apply the cascade and compute typed values. The property registry owns metadata and invalidation impact classification. Keep values that need a layout basis, such as a track percentage, typed until Layout can resolve them. [Computed style](../css/af8-computed-style-document-artifact-contract.md) · [Property impact](../css/ad7-css-owned-invalidation-impact-classification.md) |
| Layout | Generate boxes and identify their formatting roles from computed style and generated relationships. Own the distinct Flexbox, Grid, Table and Multi-Column models and algorithms, including intrinsic sizing, used geometry, positioning and fragmentation. Construct and materialize the Layout artifact and produce the Layout debug snapshots. |
| Paint | Consume final rectangles, fragment placements and coordinate spaces, stacking inputs, overflow and clip facts, and formatting-system metadata. Resolve supported stacking and paint order, compose clips and emit paint primitives. [Paint phase](aa1-paint-model-architecture-ordering-contracts.md) · [Stacking order](ab4-stacking-context-paint-order.md) |
| Browser/runtime | Supply the frame environment and resource and measurement inputs. Own retained artifact lifetime, compatibility keys, dirty-state propagation, phase work planning and coordination of phase diagnostics. [Retained rendering](ac10-retained-rendering-runtime-closeout.md) |

Keep the existing phase entry points. `layout_document` consumes
`LayoutPhaseInput`, generates a `BoxTree` from styled nodes and returns
`LayoutPhaseOutput`. The Layout pass dispatches from explicit generated
formatting roles to the owning algorithm. A container participates in its
parent's context according to its outer display and can establish a different
context for its contents. Flex, grid and table roles come from supported
computed display values. Multi-Column applies through computed column
properties on an eligible block container. HTML table display defaults
belong in UA style and participate in the cascade. CSS anonymous table fix-up
belongs to Layout, after HTML tree construction.
[CSS Display Level 3 §§2.1–2.4](https://www.w3.org/TR/2026/CRD-css-display-3-20260605/#the-display-properties)

[AO2 advanced layout CSS inputs](../css/ao2-advanced-layout-properties.md)
documents the typed values, invalidation and display fallback now available
to Layout.

## Shared layout vocabulary

| Concept | Meaning at the Layout boundary |
| --- | --- |
| Formatting context | The rules and scope used to lay out participating boxes. A box's participation, the context it establishes for descendants and its containing-block relationships are separate facts. |
| Layout item | A generated participant in a particular system, such as a flex or grid item or a table cell. The owning system decides participation, including anonymous boxes. Multi-Column consumes a flow of content. |
| Available size | The space offered on an axis by the containing context. Preserve definite and indefinite sizes and the applicable percentage basis using the existing Layout sizing vocabulary. |
| Intrinsic contribution | A content-derived size a child contributes to its parent, such as a min-content or max-content contribution. The receiving algorithm decides how to combine contributions and constraints. |
| Track | A row or column interval between adjacent grid lines. Grid owns its track sizing functions and span handling. Table rows and columns use the table model, flex items form lines, and multicol columns are fragmentainers. |
| Fragment | A placed piece of a generated box or content in a coordinate space, with source and clip information where needed. A single generated box can produce several fragments. A fragmentainer is the region into which flow is fragmented. |
| Alignment container | The reference region for the alignment subject on a given axis, such as a flex line for item cross-axis alignment or a grid area for item self-alignment. Each system defines the subject, region and relevant axes. |
| Layout result | Used container and child geometry and any produced fragments, plus the semantic facts needed downstream for positioning, overflow, clipping and stacking. Keep algorithm diagnostics on Layout's debug surface. |

Reuse shared constraints, measurement, geometry and fragment vocabulary where
their contracts fit. Keep participation, sizing and placement algorithms
specific to their formatting models.
[CSS Box Sizing Level 3 §§2–3](https://www.w3.org/TR/2026/WD-css-sizing-3-20260904/#terms) ·
[CSS Box Alignment Level 3 §3](https://www.w3.org/TR/2026/WD-css-align-3-20261008/#terms) ·
[CSS Fragmentation Level 3 §§2–4](https://www.w3.org/TR/2018/CR-css-break-3-20181204/#fragmentation-model)

## Formatting-system extension points

- **Flexbox.** Extend the existing flex context and item collection from
  generated in-flow children, including applicable anonymous text boxes.
  Flexbox owns order-modified item order, main and cross axes, reversals,
  wrapping, gaps, line formation, basis and hypothetical sizes, constrained
  grow/shrink distribution and item and line alignment. Its layout result
  includes final item placements and any ordering and stacking facts Paint
  needs. Preserve source order and identity separately from layout order.
  [CSS Flexbox Level 1 §§4–5, 8–10](https://www.w3.org/TR/2025/CRD-css-flexbox-1-20251014/#flex-items)
- **Grid.** Define the grid context, generated items, explicit lines and
  tracks, and implicit tracks. Grid owns definite and automatic placement,
  spans and occupancy, track sizing from supported functions and intrinsic
  contributions, gaps and alignment within grid areas. Automatic placement
  uses order-modified item order for the supported subset. Resolve placement
  and occupancy in the grid model before final track and item geometry.
  Export item rectangles and order or stacking inputs where applicable.
  [CSS Grid Level 2 §§6–8, 10–13](https://www.w3.org/TR/2025/CRD-css-grid-2-20250326/#grid-items)
- **Tables.** Build a table formatting tree with the wrapper, captions,
  table box, row groups, rows, column groups, columns and cells. Apply
  [CSS anonymous table box fix-up](ao7-table-formatting-tree.md) before sizing.
  The table system owns cell
  slots and spans, fixed and scoped auto sizing, cell contributions, used
  column widths and row heights, spacing and caption placement. It exports
  table part rectangles and the layer and border geometry inputs required
  by the supported painting model.
  [CSS 2.2 §§17.2–17.6](https://www.w3.org/TR/CSS22/tables.html#table-display)
- **Multi-Column.** Resolve column count and width from the container's
  used content-box inline size and the computed column count, width and
  gap. Create column boxes as fragmentainers and flow the contents into
  them in sequence. Multi-Column owns the fragmentation constraints, supported
  break selection and continuation, fill or balancing where scoped, and
  overflow. Export column and content fragment placements, clips and
  gap geometry for column rule painting. Column rules are decorations of
  the existing gaps.
  [CSS Multi-Column Level 1 §§2–5, 7–8](https://www.w3.org/TR/2024/CR-css-multicol-1-20240516/#the-multi-column-model) ·
  [Column count and width algorithm, §3.4](https://www.w3.org/TR/2024/CR-css-multicol-1-20240516/#pseudo-algorithm)

## Integration with existing Layout

- **AL normal flow.** Reuse generated box identities and source attribution,
  normal-flow constraints and nested block and inline layout. The outer box
  participates in parent flow and supplies its used size to that parent.
  The owning formatting system measures its participants as needed and
  supplies the resolved constraints for final nested flow layout.
  [AL closeout](al10-normal-flow-layout-closeout.md)
- **AM typography.** Use the Layout text measurement and line layout
  contracts for text contributions, line geometry and baselines within
  items, cells and columns. Measure and lay out using the appropriate
  computed text style and available space for that pass.
  [AM architecture](am1-text-fonts-line-breaking-and-typography-contract.md)
- **AK replaced sizing.** Consume available intrinsic dimensions and ratios
  through the existing replaced-element sizing path. The containing system
  uses the resulting contributions in its own sizing steps and supplies the
  final constraints for replaced content.
  [AK replaced sizing](../platform/ak7-image-replaced-element-sizing.md)
- **AN positioning and floats.** Reuse generated participation and
  containing-block references, including the distinction between flow and
  visual geometry. Out-of-flow positioned children stay outside in-flow
  item sizing and placement. The owning system provides any supported static
  anchor or grid-area reference to the common positioning path. Layout
  places in-flow flex and grid items without float placement or clearance.
  CSS still applies any display transformations required by computed-value
  rules before Layout determines item participation. Floats in nested block
  content use that context's exclusions and clearance. Each system must
  document unsupported positioned or floated cases.
  [AN placement](an10-positioning-floats-fragmentation-closeout.md) ·
  [CSS Flexbox Level 1 §3](https://www.w3.org/TR/2025/CRD-css-flexbox-1-20251014/#flex-containers) ·
  [CSS Grid Level 2 §5.1](https://www.w3.org/TR/2025/CRD-css-grid-2-20250326/#grid-containers)
- **AN fragments.** Reuse continuous box and inline fragments, typed break
  controls, candidate boundaries and clip data. AN supplies the representation
  for continuous flow. Each system owns the applicable break opportunities
  and fragmentation behavior within its own formatting rules. AO's scoped
  Multi-Column continuation must preserve source identity while placing
  successive fragments in separate column coordinate spaces.
  [AN continuous fragments](an9-continuous-fragment-output.md)

## Paint and retained rendering

Paint uses the current phase output, including results materialized from
compatible retained Layout. Flex and Grid supply used item geometry and any
order-modified sequence and stack participation needed for the supported
painting rules. Tables supply wrapper, part, cell and caption placements and
the metadata for applicable background and border operations. Multi-Column
supplies placed fragments, clipping and geometry for column rules, with
computed rule appearance supplied through the Paint input. Paint resolves
stacking and emits operations from these facts. Keep item collection, size
resolution, cell placement, breaking and balancing inside Layout. If Paint
needs a missing placement or formatting fact, extend the typed Layout
handoff. [Layout and Paint contracts](v1-rendering-architecture-ownership-phase-contracts.md)

CSS compares the old and new computed styles and reports invalidation impact.
A change affecting box roles, intrinsic contributions, placement, fragmentation
or Layout-owned metadata invalidates retained Layout and dependent Paint.
Frame environment, text metrics and replaced intrinsic metadata also affect
Layout reuse through the runtime's existing inputs and generations.
Browser/runtime schedules or reuses phases from these inputs. Layout owns
artifact contents and materialization, including reconstruction of
current-frame relationships. A clean compatible frame can reuse both Layout
and Paint. Retained Layout must preserve the semantic facts that fresh Layout
supplies to Paint.
[AC6 Layout reuse](ac6-retained-layout-artifact-foundation.md) ·
[AC7 Paint reuse](ac7-retained-paint-artifact-reuse-repaint-planning.md)

## Scope and implementation evidence

AO targets representative static Flexbox, Grid, table and Multi-Column
behavior through the issue sequence below. Each implementation issue defines
its supported subset and the behavior of unsupported inputs at the owning
phase boundary. Dispatch must preserve explicit formatting-system semantics.
Any fallback for unsupported behavior needs a documented rule and a regression.
Layout owns the limits on algorithmic work driven by authored input, such as
implicit track growth, table span expansion and column continuation.

| Issues | Extension and required evidence |
| --- | --- |
| [AO2](https://github.com/joris97jansen/borrowser/issues/1183) | Add typed CSS longhands, shorthand expansion, computed defaults and impact classification. Exercise valid and unsupported declarations and changes that affect Layout. |
| [AO3](https://github.com/joris97jansen/borrowser/issues/1184) · [AO4](https://github.com/joris97jansen/borrowser/issues/1185) | Extend Flexbox participation and ordering, then line sizing, flexing and alignment. Assert item membership, line assignment, contributions and final sizes and offsets. |
| [AO5](https://github.com/joris97jansen/borrowser/issues/1186) · [AO6](https://github.com/joris97jansen/borrowser/issues/1187) | Add Grid participation and placement, then track sizing, intrinsic contributions and item alignment. Assert explicit and implicit tracks, spans, used track sizes and item rectangles. |
| [AO7](https://github.com/joris97jansen/borrowser/issues/1188) · [AO8](https://github.com/joris97jansen/borrowser/issues/1189) | Add table tree generation and fix-up, then fixed and scoped auto sizing. Assert anonymous boxes, slot assignment, the selected algorithm, sizes and placements. |
| [AO9](https://github.com/joris97jansen/borrowser/issues/1190) | Add column geometry, rules and scoped flow across columns. Assert used count and width for a container narrower than its available space, plus fragments, breaks or continuation and overflow. |
| [AO10](https://github.com/joris97jansen/borrowser/issues/1191) · [AO11](https://github.com/joris97jansen/borrowser/issues/1192) | Exercise text and image contributions, positioning and fragmentation, retained invalidation and clean reuse. Use representative [AG fixtures](../conformance/ag6-fixture-discovery-and-metadata.md) to verify Layout geometry and engine snapshots to verify Paint's geometry, clipping and paint operations. |
| [AO12](https://github.com/joris97jansen/borrowser/issues/1193) | Summarize implemented behavior, evidence and remaining gaps. |

Layout snapshots are deterministic internal regression contracts. Record
generated roles, stable traversal order, constraints, decisions relevant to
each system and final geometry for a fixed style tree, layout environment,
measurement inputs and replaced metadata. Browser coordinates capture of
Layout, Paint and work-plan diagnostics. Each phase owns its diagnostic
content.
Review AO implementations against the phase ownership table and use snapshots
of semantic decisions to verify that Layout supplies the outcomes Paint uses.

Deferred beyond AO are subgrid, masonry, full table compatibility, complete
fragmentation and paged media, CSS regions, container queries, CSS containment,
scroll-driven layout, dynamic JavaScript-driven layout changes and layout
APIs, layout worklets and browser-specific quirks beyond documented static
behavior. Optional capabilities within the milestone, such as column
balancing or collapsed table borders, are scoped in their implementation
issues. [Engine feature gaps](../engine-feature-gap-tracker.md#advanced-layout-systems)
