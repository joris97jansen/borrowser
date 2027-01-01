# AO10 advanced layout integration

[AO10](https://github.com/joris97jansen/borrowser/issues/1191) exercises the
shared Layout and retained-rendering paths across [Flexbox](ao4-flex-sizing-and-alignment.md),
[Grid](ao6-grid-sizing.md), [Tables](ao8-table-layout.md) and
[Multi-Column](ao9-multi-column-layout.md).

| Formatting system | Shared sizing inputs | Placement and fragments |
| --- | --- | --- |
| Flexbox | A row basis can use AM text contributions or AK natural image dimensions and ratios. Column layout can measure wrapped content at the offered cross width. | Direct in-flow children form flex items. Normal-flow descendants use the item's containing block. |
| Grid | The column pass uses text and replaced element contributions. The row pass can measure items after the used column width is known. | In-flow items use the used grid area as their containing block. Grid tracks and areas remain Layout geometry. |
| Tables | Auto-width tracks use cell min-content and max-content, including text and images. Fixed layout uses track and first-row width hints. Cells lay out their contents at their used span width in both modes. | Cells and captions establish normal-flow containing blocks. The wrapper, grid parts and cell contents use the continuous fragment projection. |
| Multi-Column | Used column widths constrain normal text measurement and replaced sizing. Direct lines can flow into successive columns. A direct block and its descendants move together. | Column fragmentainers preserve the source boxes or line ranges. A direct in-flow block uses the assigned column's inline basis. |

Flex and Grid use AN's positioned-box pass after in-flow layout. Direct
absolute children stay out of item collection and resolve supported insets
against the nearest supported positioned ancestor's padding box. Fixed
children use the viewport reference where supported. The container content
origin supplies the fallback static anchor. Flex-specific static alignment,
absolute Grid area references and table-specific positioned references
remain deferred. Absolute and fixed boxes stay out of Multi-Column
fragment filling and retain their AN references.

The `float` and `clear` properties have no placement effect on direct Flex
or Grid items. Floats inside an item's block flow or a table cell or caption
use that context's normal float placement. Table internals have no separate
float placement algorithm. A shared-flow float in Multi-Column selects
continuous block layout. A float scoped to an independent descendant does
not cause that fallback. Column-aware float and positioned fragmentation,
fragmentation inside direct column blocks, and Flex, Grid and Table
continuation remain deferred. Flex and Grid boxes and their inline content
still appear in the continuous fragment projection.

CSS classifies computed geometry changes for Layout and Paint. Browser
consumes that classification together with the document layout-input,
text-measurement and replaced-metadata generations. A changed input can
rebuild Layout and its dependent Paint. Compatible clean frames reuse the
artifacts. The tests exercise each formatting system's CSS changes, Grid
text mutations and DPR-dependent measurements, and a late natural image
size that changes its flex sibling's painted position. Layout regressions
cover a mixed-content cell sizing a Grid track, line fragments flowing
across columns, and explicit positioned insets in Flex and Grid.

The Flex, Grid and Table snapshots expose bases, contributions or used tracks.
The containing-block and absolute-positioning snapshots identify the selected
AN reference. The Layout phase snapshot adds `column-flow=blocks`,
`column-flow=lines` or `column-flow=continuous` for laid-out Multi-Column
boxes. The fragmentation snapshot shows the resulting column placements and
their sources. These are internal regression contracts.

- [CSS Flexbox Level 1 §§4–4.1 and §9](https://www.w3.org/TR/2025/CRD-css-flexbox-1-20251014/#flex-items)
- [CSS Grid Level 2 §§5.1, 10 and 12](https://www.w3.org/TR/2025/CRD-css-grid-2-20250326/#grid-containers)
- [CSS 2.2 §17.5.2](https://www.w3.org/TR/CSS22/tables.html#width-layout)
- [CSS Multi-Column Level 1 §§2 and 7](https://www.w3.org/TR/2024/CR-css-multicol-1-20240516/#the-multi-column-model)
