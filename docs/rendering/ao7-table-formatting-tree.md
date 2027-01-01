# AO7 table formatting tree

The Browser UA stylesheet provides the HTML table display defaults. The parser
supplies the DOM, including implied table bodies and rows from HTML tree
construction. CSS applies the cascade and computes display, including AO2
blockification. Layout then generates the table tree from those computed roles.
The same fix-up applies to CSS table displays on ordinary HTML elements.

## Structure and source association

A block table or an atomic inline table generates a wrapper with caption boxes
and one grid box. The grid establishes the table formatting context. Its
children are row groups, rows, column groups and columns. Header, body and footer
groups retain distinct roles. Rows contain cells, column groups contain columns,
and cells and captions contain normal-flow content.

The wrapper carries the table element's source for the current normal-flow
projection. The generated grid uses the same style source as its anchor.
Element-backed parts keep their own source ID. Anonymous repair boxes use the
styled parent as their source anchor and have no direct DOM identity. An
anonymous wrapper at the root of a standalone styled subtree uses that source
as its anchor. BoxTree and Layout snapshots expose table roles, parentage and
source association. Retained Layout materializes the same boxes and relationships.

Captions retain their relative source order before the grid. Grid children
retain their relative source order. This tree order is independent of eventual
caption placement and visual ordering of header and footer groups.

## Fix-up

Layout follows the construction rules in CSS 2.2 §17.2.1 for the supported
generated box types.

1. Discard boxes under columns and non-column boxes under column groups. Ignore
   whitespace-only text runs between table parts and at table boundaries where
   the adjacent generated boxes are proper table descendants. Suppressed
   children such as comments and `display:none` do not break a run.
2. Wrap each consecutive run of improper grid or row-group children in an
   anonymous row. Wrap each consecutive run of improper row children in an
   anonymous cell. Non-whitespace text and ordinary elements can contribute
   cell content.
3. In ordinary flow, wrap orphan cell runs in anonymous rows, then wrap runs of
   orphan table parts in a table. The wrapper is atomic inline when its parent
   is an inline box. Repair also applies inside generated cells, which can
   contain a nested table when the source has incompatible nesting.

A CSS table row directly under the grid is valid. An implied HTML `tbody`
comes from the parser and retains a DOM source. Box construction runs against
the current computed display each time Layout regenerates, including when a
style override changes an element into or out of a table role.

## Scope of the geometry

AO7 uses the normal-flow geometry and paint path for the generated boxes. AO8
will assign slots and spans, split wrapper and grid sizing inputs, apply
fixed and auto sizing, and position captions and row groups. Table-specific
alignment, paint layers, collapsed borders, fragmentation, and positioning
references are outside AO7. The UA properties here cover display defaults.
Presentational hints, collapsed visibility, and table-specific UA metrics
remain deferred.

- [CSS 2.2 §§17.2.1 and 17.4](https://www.w3.org/TR/CSS22/tables.html#anonymous-boxes)
- [CSS Display Level 3 §2.2, table display](https://www.w3.org/TR/2026/CRD-css-display-3-20260605/#valdef-display-table)
- [CSS Tables Level 3 Working Draft, 16 December 2025, §2.2](https://www.w3.org/TR/2025/WD-css-tables-3-20251216/#fixup)
- [HTML Living Standard §13.2.6.4, table insertion modes](https://html.spec.whatwg.org/multipage/parsing.html#parsing-main-intable)
- [HTML Living Standard §15.3.8, table display defaults](https://html.spec.whatwg.org/multipage/rendering.html#tables-2)
