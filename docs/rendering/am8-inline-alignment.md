# AM8 line height and inline alignment

CSS computes the inherited `line-height` and `text-align` values and the
non-inherited `vertical-align` value. Layout resolves line geometry with the
active text measurer. Paint and hit testing use the resulting fragment
positions.

## Vertical geometry

For `normal`, the selected-face measurer uses the font's ascent, descent and
line gap. The desktop egui adapter still supplies its deterministic fallback
metrics and normal height. The face-matched desktop paint handoff is later
typography work.

A unitless multiplier uses the element's computed font size. An absolute
length or a percentage already resolved to a CSS pixel length by CSS uses
that length. A child with a different font size can therefore resolve an
inherited number differently, while an inherited percentage keeps the
parent's computed length.

Each text fragment, ordinary inline box and block strut has an ascent and
descent contribution. Layout splits the difference between the preferred line
height and the font's ascent plus descent equally around the baseline.
Negative leading brings the line edges inward. The font paint box can extend
past the line edges, and a tight line's baseline can fall outside its advance
rectangle. Ordinary inline decoration bounds use the font ascent and descent
with block-axis borders and padding added to the paint bounds.

Baseline-aligned boxes contribute their largest ascent and descent to the
line. A replaced element uses its bottom margin edge as its baseline. Atomic
inline blocks use the same approximation pending last-line baseline support.
For `top` and `bottom`, atomic inline boxes position their margin edge at the
corresponding line edge. Layout grows the line to fit the tallest such box
and uses the strut and baseline-aligned boxes to constrain the baseline.
A bottom-aligned box can grow the ascent first. A taller top-aligned box takes
the remaining height below. This rule gives deterministic placement where
CSS 2.1 allows multiple baselines to produce the same minimum line height.

Every emitted line starts with the formatting host's strut. Consecutive
forced breaks can emit a blank line with that strut. Empty or collapsed-only
content creates no line. A final forced break terminates its current line.

CSS accepts `baseline`, `top` and `bottom`. Alignment of whole ordinary inline
subtrees, `middle`, `text-top`, `text-bottom`, `sub`, `super` and length or
percentage shifts are deferred. Ordinary inline boxes use baseline alignment.
Unsupported values are rejected during CSS declaration processing.

## Horizontal geometry

Layout fits and wraps content before aligning it. It applies the same
horizontal offset to the text, inline decoration slices and atomic boxes
of each line. The line's available span comes from the formatting host or
the current float band, after inline insets. Space that the line breaker
allows to hang stays in the advance rectangles. At soft wraps, trailing
`pre-wrap` spaces are excluded from alignment. At explicit breaks and at the
end of content, the spaces count up to the available span.

In the horizontal left-to-right subset, `start` maps to `left` and `end`
maps to `right`. `center` uses half the remaining space. Lines wider than
their available span start at the left edge. `justify` also uses the start
edge as a fallback and leaves the space between fragments intact. Right-to-left
alignment, bidi, writing modes, last-line and justification controls are
deferred.

## Regression contract

The internal version 3 inline-line snapshot records the block strut and
computed alignment, line offset, baseline and vertical extents, effective
fragment alignment, and each text or inline fragment's resolved line height
and leading. It replays against the same Layout input as the line-placement
regressions. Paint and hit-test regressions assert the same positioned bounds
for visible content.

The supported model follows [CSS 2.1 §§9.4.2 and 10.8](https://www.w3.org/TR/2011/REC-CSS2-20110607/visudet.html#line-height)
and [CSS Text Level 3 §§4.1 and 6.1](https://www.w3.org/TR/2026/CRD-css-text-3-20260814/#text-align-property).
