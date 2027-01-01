# AO6 Grid track sizing and item alignment

[AO6](https://github.com/joris97jansen/borrowser/issues/1187) turns the
[logical grid areas from AO5](ao5-grid-placement.md) into final layout
geometry. CSS computes typed track lists, gaps and alignment values. Layout
sizes tracks from the generated in-flow items, lays out each item against its
area and passes its ordinary box geometry to Paint. The sizing result and
item evidence are retained alongside placement.

## Track sizing

Explicit tracks use the expanded template, including integer repeats.
Implicit tracks cycle through the computed automatic list, ending the pattern
immediately before the explicit grid and starting it again immediately after.
Each axis uses the single-track contributions first, then considers spans in
increasing length. The supported spanning calculation shares unmet space
across eligible tracks, accounts for internal gutters and combines equal
spans before changing track sizes. Flex tracks start from their base sizes
and divide the remaining space. A fraction that would fall below a base size
freezes at that base and the other fractions are recalculated. A positive
fraction sum below one leaves some space unassigned.

Lengths and percentages can set fixed bounds, and `minmax()` can combine
lengths, percentages, intrinsic keywords and a flexible maximum. The minimum
wins when fixed bounds cross. `auto`, `min-content`, `max-content` and
`fit-content()` use item contributions. `fit-content()` caps intrinsic
growth and preserves the base size. An eligible `auto` maximum stretches
when content alignment requests it and free space is positive.

Column contributions use Layout's existing text measurement and replaced
image sizing. They include item box edges and margins, and take specified
inline sizes and inline min/max constraints into account. Layout measures
natural row contributions after resolving columns so line wrapping and
image aspect ratio can affect row heights. A visible or clip overflow item
can supply a content-based automatic minimum if it touches an auto minimum
track and its multi-track span crosses no flexible track. Scroll-container
overflow instead uses the explicit minimum and box edges. Each item's final
area provides the containing width and height for percent-sized items and
relative insets. The measurement pass reuses intrinsic inline contributions
within a layout and reuses a natural row measurement when its column width
matches.

An inline grid's intrinsic widths come from its column tracks and gaps.
An auto-height grid derives its content height from the natural row sizes and
fixed gutters. In that intrinsic calculation, percentage tracks behave as
`auto` and percentage gaps contribute zero. Final layout resolves the
percentages against the used container extent. This can cause the tracks or
items to overflow without feeding the overflow back into the container size.
On the indefinite axis, flexible tracks derive a fraction from their base
sizes and the max-content contributions of their items.

## Alignment and overflow

`justify-content` and `align-content` position the group of tracks and may
distribute extra space between them. An item spanning several tracks also
spans their used gutters. `justify-items` and `align-items` set default item
alignment and the corresponding self properties can override them. Start,
end, center, stretch and safe or unsafe positions use the item's margin box.
`normal` stretches an auto-sized ordinary item and preserves natural image
sizes. An explicitly stretched auto image axis takes the area's offered size.
An explicit item size can overflow a fixed area. Safe positioning falls back
to the start on overflow. Paint's usual overflow policy controls clipping.

The internal Grid snapshot records the template and automatic track
definitions, logical areas, sizing space and used gaps, resolved track
positions and sizes, outer minimum/min-content/max-content contributions,
item alignment choices, and final item rectangles. Block contributions are
measured when the row sizing functions need them.

## Remaining scope

Subgrid, masonry and auto-fill/auto-fit are unsupported CSS inputs. The
Grid layout subset defers full mixed-function spanning redistribution,
baseline-sharing groups, auto margins, orthogonal writing modes, and the
second column-sizing pass for block-dependent inline contributions. Native
controls use their existing anonymous outer projections. Grid-specific
absolute containing blocks and fragmentation remain deferred.
[AO11](ao11-advanced-layout-paint.md) covers order-modified painting.

[CSS Grid Layout Level 1, §§5.2, 6.2, 6.6, 7.2, 7.6, 10 and 11](https://www.w3.org/TR/2025/CRD-css-grid-1-20250326/#layout-algorithm)

[CSS Box Alignment Level 3, §§4–6 and 8](https://www.w3.org/TR/2026/WD-css-align-3-20261008/)
