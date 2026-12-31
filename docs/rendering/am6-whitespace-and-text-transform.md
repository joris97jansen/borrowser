# AM6 Whitespace processing and text transformation

[AM6](https://github.com/joris97jansen/borrowser/issues/1167) applies
[computed typography](../css/am2-typography-property-foundation.md) to
document inline text. Layout normalizes whitespace across text nodes and inline
boxes, then applies case mapping before passing each span to Text/Fonts.
Natural height, intrinsic sizing, line placement and the replay for Paint use
the same normalization. DOM text and its UTF-8 byte offsets remain the source
of record. [CSS Text Level 3 §§2–4, 14 August 2026](https://www.w3.org/TR/2026/CRD-css-text-3-20260814/#transforming)

| Computed `white-space` | Spaces and tabs | Segment breaks | Soft wrapping |
| --- | --- | --- | --- |
| `normal` | Collapse | Collapse to a space | At collapsible spaces and atomic boundaries |
| `nowrap` | Collapse | Collapse to a space | Disabled |
| `pre` | Preserve | Force a new line | Disabled |
| `pre-wrap` | Preserve | Force a new line | After a sequence of preserved spaces or tabs, and at atomic boundaries |
| `pre-line` | Collapse | Force a new line | At collapsible spaces and atomic boundaries |
| `break-spaces` | Preserve | Force a new line | After every preserved space or tab, and at atomic boundaries |

The HTML parser normalizes source newlines to LF. In DOM text, LF is a segment
break and a remaining CR is treated as a space. In collapsing modes Layout
removes spaces and tabs adjacent to the break within the same source span
before collapsing or preserving the break. Collapsing modes retain the
existing treatment of form feed as whitespace. NBSP and other Unicode spaces stay in the text run.
The engine uses a fixed expansion of eight ordinary spaces for each preserved
tab, measured with the tab's text style. This expansion is one unit even in
`break-spaces`. Browser's default stylesheet sets `white-space: pre` for
`pre` elements, and author CSS can override it. [HTML Living Standard §15.3.3](https://html.spec.whatwg.org/multipage/rendering.html#flow-content-3)

A collapsible sequence can span inline box boundaries. The first contributing
separator supplies the space's style and source range. A later collapsed
separator can supply a wrap opportunity when its own style allows wrapping.
Wrapping around an atomic uses the `white-space` mode of the nearest common
inline ancestor, or the formatting host when they have no shared ordinary
inline ancestor. Whitespace-only text with preserved spaces or segment breaks
participates in box generation, including in otherwise empty anonymous
inline formatting contexts.

Layout trims collapsible spaces at the start and end of the context, at soft
wraps, and on either side of forced breaks. An HTML `br` participating as an
ordinary inline ends the current line under every mode. Consecutive forced
breaks can produce empty lines, and a final break has no following line by
itself. Preserved spaces
retain their paint advance. A trailing `pre-wrap` sequence can hang for line
fitting and min-content sizing. An intervening inline border or padding
prevents hanging. Inline margins still count toward fit while allowing the
space to hang. Max-content sizing and occupied line geometry include its
advance. `break-spaces` counts the preserved trailing advances
when fitting and measuring the line.

`text-transform: none` passes through the normalized text. `uppercase` and
`lowercase` use the Rust toolchain's unconditional Unicode scalar mappings.
A source scalar can expand to several output scalars, and measurement and Paint
receive that expanded text. Contextual mappings such as Greek final sigma,
language-specific mappings such as Turkish dotted and dotless I, and
`capitalize` require additional text context and remain deferred.

The [inline item snapshot](am5-text-run-and-shaping-contract.md#measurement-and-paint)
records escaped original and processed spans, source ranges, computed
`white-space` and transform, and the normalization applied to surviving
items. Trimmed source characters produce gaps in the item ranges.

Deferred whitespace behavior includes position-dependent tab stops, authored
`tab-size`, language-dependent segment break removal, and full interaction with bidi and
text alignment. [AM7](am7-line-breaking.md) applies Unicode line-break classes
to the normalized document text. Native form
controls keep their separate value, wrapping and editing pipeline.
