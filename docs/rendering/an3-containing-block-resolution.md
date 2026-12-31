# AN3 containing block resolution (#1174)

Layout resolves containing blocks from generated boxes and computed style.
The W5 and Y5 identifiers still record generated ancestry. On layout output,
`containing_block_for(BoxId)` exposes the selected reference, source box,
used geometry and percentage bases. Later positioning passes can use that
query. Paint continues to consume Layout's geometry, and Browser coordinates
retained artifacts.

## Reference selection

| Subject | Reference |
| --- | --- |
| Root of continuous layout, including the document element | Initial containing block at the canvas origin |
| Static, relative and sticky descendants | Content edges of the normal-flow containing block selected by W5, including anonymous blocks that establish inline formatting contexts |
| Absolute with an eligible positioned ancestor | Padding edges of the nearest positioned generated ancestor |
| Absolute with no eligible positioned ancestor | Initial containing block |
| Fixed | Viewport reference at the canvas origin |

The initial and fixed references have distinct identities and share the
continuous viewport dimensions. Layout receives the width available to the
document and the measured viewport height, before scroll content extends the
visible frame. Document content height remains independent. Width-only
callers have an indefinite height. A supplied zero height is definite.
The continuous static renderer uses this same reference model. A paginated
print target requires a used page area and its own fixed reference. Print
media selection and supplied print facts alone do not provide either.
See [CSS 2.2 §10.1](https://www.w3.org/TR/CSS22/visudet.html#containing-block-details)
and [CSS Positioned Layout 3 §2.1](https://www.w3.org/TR/2025/WD-css-position-3-20251007/#def-cb).

The nearest positioned inline ancestor can need the edges of multiple line
fragments. For ordinary in-flow inline boxes in that case, AN3 uses the
initial containing block and reports the skipped ancestor. It does the same
for the unsupported replaced-inline ancestor case. An absolutely or fixed
positioned non-replaced inline element provides the reference of a block
container because its display blockifies. Eligible sources in a deferred
out-of-flow subtree keep their source IDs, with unavailable geometry until a
placement pass lays them out. See
[CSS Display 3 §2.7](https://www.w3.org/TR/css-display-3/#transformations).

## Geometry and percentage bases

Layout reports coordinates from the current pre-offset geometry pass. A
measured atomic inline box and its descendants can have definite reference
dimensions while the line supplies their translation. Those references
report their origins as unavailable. Content and padding sizes derive from
used Layout sizes. A flex item sized as a block container provides its
own content edges to its normal-flow block children. For normal-flow block
sizing, the inline percentage basis is the content width and the block
percentage basis comes from the definite-height path used by layout.
An auto-height content box can have a measured height and an indefinite
percentage basis. Current inline and flex sizing retain their existing
restrictions on block-axis percentages. See
[CSS Box Sizing 3 §4.1](https://www.w3.org/TR/2026/WD-css-sizing-3-20260904/#percentage-sizing).

For the root sizing path, a supplied viewport height makes supported
block-axis percentages resolvable. For absolute positioning, the used
padding-box dimensions are the reference dimensions even if the source
box's height came from content. The viewport reference supplies the
corresponding dimensions for fixed positioning. Horizontal inset percentages
depend on reference width and vertical inset percentages on reference
height for relative, absolute and fixed positioning.
[AN4 relative placement](an4-relative-positioning.md) uses the supported
percentage bases and keeps this reference query in pre-offset coordinates.
Sticky insets use a scrollport
when scroll-dependent behavior is implemented. See
[CSS Positioned Layout 3 §3.1](https://www.w3.org/TR/2025/WD-css-position-3-20251007/#insets).

## Retention and evidence

Retained Layout materializes the same reference IDs, dimensions and bases
as the original output. Its key includes the measured height and distinguishes
an unspecified height from zero. The existing screen width key keeps its
half-pixel bucketing. Reference geometry reports the source width used to
build the artifact.

`to_containing_block_debug_snapshot` is internal regression evidence. It
lists each box in generated order, names the initial or fixed reference or
the generated box and relevant edge, and reports the reference origin,
dimensions, block percentage basis and inline fallback. These frame-local
IDs are deterministic for equivalent layout inputs.

[AN4](an4-relative-positioning.md) and [AN5](an5-absolute-positioning.md)
use these references for relative and absolute positioning.
[AN6](an6-fixed-sticky-positioning.md) uses the fixed viewport reference and
preserves the normal-flow reference for sticky boxes. Inline
fragment references, transforms, anchor positioning, paged layout and
scroll-dependent sticky constraints remain deferred.
