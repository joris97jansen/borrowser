# AN7 float placement and avoidance

Layout consumes computed physical `float: left` and `float: right` on
supported block-container children. Box generation gives each float a
block-level placement role and preserves its generated source order.
`float: none` keeps ordinary participation. Absolute and fixed positioning
take precedence, and direct flex items continue to participate in flex.
Blockification does not change the computed style. Flow and positioning
references, including relative offsets, remain separate.

In each block formatting context, earlier floats exclude their margin boxes.
A float starts at or below its hypothetical flow position, the top of its
containing block and the top of the most recent float in its context. Layout
chooses the highest fitting vertical band and aligns the float to its side
of that band. Adjacent floats can share a band. If the float cannot fit,
Layout tries the bottom edge of the first float that constrains it. An
oversized float in an unobstructed band aligns to its own edge and overflows
toward the opposite edge. Collision tests include that overflow span,
including earlier floats outside the containing block. Auto non-replaced
widths use the existing
shrink-to-fit sizing model. Images and video posters use the AK image sizing
and intrinsic metadata path.

Ordinary blocks keep their normal border-box placement and percentage basis.
Their lines use the width left between the floats intersecting each line.
An empty line that cannot fit its first unbreakable unit advances to the
next candidate band. A taller incoming unit can wrap to a new line when it
would change an already started line's band. Independent block formatting
contexts and block-level images try the available band at their resolved
border-box size and move below obstructing floats when necessary. Independent
contexts start with their own float list and include their floats in their
automatic block extent. Ordinary nested blocks share the surrounding list
and keep their normal block height. A float's own subtree has an independent
context.

A direct float between inline runs serves as a placement boundary. Generated
anonymous block runs share the enclosing float context. A float that starts
a run can therefore affect the first resulting line. A float following text
starts after the preceding anonymous run's measured height. Mid-line float
insertion and floats below ordinary inline wrappers await further inline-flow
work.

Layout retains one shared exclusion list per block formatting context. Each
inline host records its coordinate origin and the prefix of earlier floats it
can see. Layout also records the bands used for float and block placement. The advanced-flow snapshot
exposes the float role, formatting context, margin box and selected band.
The inline-line snapshot exposes the available rectangle alongside the
occupied geometry. Fresh and materialized Layout replay the same line
placement for Paint and hit testing. Paint consumes the resulting geometry
through its existing box and inline paths.

Clearance is AN8 work. Complete float and margin-collapse interaction,
float-sensitive intrinsic contributions, independent blocks shrinking beside
floats, logical float values, float behavior on native controls and complete
CSS float painting order are outside this subset.

[CSS 2.2 §§9.4.1 and 9.5](https://www.w3.org/TR/CSS22/visuren.html#normal-flow)
[CSS 2.2 §§10.3.5–6 and 10.6.7](https://www.w3.org/TR/CSS22/visudet.html#float-width)
