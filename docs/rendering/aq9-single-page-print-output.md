# AQ9 single-page print output (#1214)

Browser hands the active target's supplied CSS-pixel size and margins to
Layout during frame preparation. CSS continues evaluating print media rules
against the supplied page-box dimensions. Layout computes the page area,
which supplies the initial containing block's width and height, following
[CSS Paged Media 3 §3](https://www.w3.org/TR/2023/WD-css-page-3-20230914/#page-model)
and [CSS 2.2 §10.1](https://www.w3.org/TR/CSS22/visudet.html#containing-block-details).
Zero margins are the default. Signed margins can extend the area beyond
the sheet. Overconstrained area dimensions become zero. An unavailable
page box or unrepresentable page area uses continuous geometry under print
media and reports zero page fragments.

The one page box starts at the page origin and has one fragmentainer that
covers its content area. AN9 box and line fragments use coordinates relative
to the page area, with the existing atomic-inline coordinate conventions.
All materialized flow belongs to that one page, including overflow beyond
its bounds. The diagnostic projection carries candidate break boundaries
and CSS-computed `break-before`, `break-after`, and `break-inside` metadata,
including supported legacy aliases. See
[CSS Fragmentation 3 §§2–4](https://www.w3.org/TR/2018/CR-css-break-3-20181204/#fragmentation-model)
for the fragmentation model and eventual break semantics.

The retained Layout artifact preserves page geometry. The compatibility key
distinguishes continuous and print output and compares used page rectangles
exactly. Changing supplied margins invalidates Layout and Paint while CSS
Style can still reuse compatible media results. The Layout fragmentation
snapshot reports page count, box, area and break metadata in stable traversal
order. The phase-boundary snapshot and retained Paint artifact also expose the
page geometry.

Paint draws a white page background and replays the ordinary document
primitives at the area origin. Content is clipped to the intersection of the
area and the sheet, in addition to the existing viewport and overflow clips.
Element backgrounds respond to computed print styles. Print frames are static
and skip document input routing.

Authored `@page` size and margin declarations remain parsed data pending a
page cascade. Margin boxes, running headers and footers, counters, named and
pseudo-pages, widows and orphans, page floats, repeated fixed-position content,
and continuation onto subsequent pages remain deferred. CSS viewport units in
print retain their declaration fallback until CSS receives a first-page-area
basis. Authored canvas and page decoration, printing UI, and export are also
outside the supported subset.
