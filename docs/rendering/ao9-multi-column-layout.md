# AO9 Multi-Column layout

[AO9](https://github.com/joris97jansen/borrowser/issues/1190) adds a column
fragmentation context to the static Layout pipeline. It consumes the
[computed column properties](../css/ao2-advanced-layout-properties.md),
including the longhands produced by the `columns` shorthand.

## Container sizing and placement

A supported non-replaced block container establishes a Multi-Column context
when either `column-count` or `column-width` is non-auto. The container keeps its
outer participation and sizing rules and forms an independent flow scope.
Flex, grid, table, inline and inline-block containers are outside this subset.

Layout computes used count and width from the container's used content-box
inline size. A percentage gap uses the same content-box size and `normal`
uses one em. A width hint has a 1px floor when finding how many columns fit.
Layout caps the used count at 1,024 and distributes the remaining inline space
among the used columns, with a zero floor for width. Column boxes are generated
as content is assigned, so empty trailing columns require no allocation.

The supported fragmentainers form one horizontal row, ordered left to
right. Direct in-flow blocks use the normal sizing path with the used
column width. Each direct block, including a replaced box or a mixed-flow
anonymous text run, is kept whole with its descendants. A container hosting
inline content directly can break between its line boxes. It reuses the
existing line engine, including the sizes and placement of inline replaced
elements. The same line ranges and offsets drive fragment projection, paint
and hit testing.

The default fill balances at the supported block or line boundaries before
placing content in order. `balance-all` behaves the same for this single
row. Layout bounds the balance search and respects used block sizing.
Overlapping flow can yield a fitting height above the minimum. With
`auto`, content fills in order using the available height. In unconstrained
auto-height flow only explicit column breaks split that sequential flow.
`break-before: column` and `break-after: column` force a break at an interior
boundary between direct blocks. A forced break preserves the incoming
start margin. A capacity break truncates the adjoining gap. AN preserves the
typed before, after and inside controls and candidate boundaries. Avoidance,
break propagation, widows and orphans remain deferred.

When a height constraint or a forced break requires more columns, their
geometry continues in the inline direction. An oversized block or line
occupies a column and can overflow it. Existing container overflow policies
provide clipping. Pointer hit testing remains bounded by the existing
ancestor box bounds, including for visible overflow. Relative offsets follow
the placed flow geometry. Inline percentages resolve against the assigned
column. Absolute and fixed boxes keep their existing positioned containing
blocks and are excluded from column filling. The
static anchor of a direct positioned child follows the preceding block's
column translation when available. Independent descendant formatting
contexts still handle their own floats. A float sharing the multicol flow
uses continuous layout across the container.

## Fragment and paint handoff

The AN fragmentation projection exposes column rectangles, source block
IDs or ranges of the owner's lines, start-break reasons, and overflow
column markers. This uses the same coordinate-space convention as existing
box and line fragments. Used geometry and source structure survive retained
Layout materialization. A gap between populated columns can carry a centered
rule rectangle with computed width, style and resolved color. Rules consume
no space. [AO11](ao11-advanced-layout-paint.md) paints solid rules using
those rectangles and the current computed appearance.

Remaining work includes fragmentation inside direct child blocks (including
paragraphs), spanners, column-aware float and positioned fragmentation,
intrinsic contribution refinements, other writing modes, overflow scrolling
and continuation across multiple page areas. Existing print layout still
has one page area.

[CSS Multi-column Level 1 §§2–5, 7–8](https://www.w3.org/TR/2024/CR-css-multicol-1-20240516/#the-multi-column-model),
16 May 2024 Candidate Recommendation Snapshot.
[CSS Fragmentation Level 3 §§4–5](https://www.w3.org/TR/2018/CR-css-break-3-20181204/#breaking-rules),
4 December 2018 Candidate Recommendation.
