# AM7 Document line breaking

CSS supplies computed word-break, overflow-wrap, and white-space values.
Layout normalizes whitespace and case before passing stretches of consecutive
text to the Text crate. Ordinary inline box edges and style changes are
transparent to Unicode analysis. Atomic inlines and forced breaks delimit
stretches. Text supplies UTF-8 byte boundaries for default Unicode
opportunities and extended grapheme clusters. Layout maps those boundaries to
styled inline items, applies CSS wrapping controls, and feeds the resulting
opportunities to the same run builder for intrinsic sizing and line placement.
Paint receives positioned fragments.

| Control | Supported behavior |
| --- | --- |
| Normal breaking | Wrap at collapsed spaces, Unicode punctuation opportunities and default ideographic boundaries. Honor Unicode glue, word joiners and zero-width spaces. |
| Word-break break-all | Add ordinary opportunities between adjacent alphanumeric grapheme units. Default punctuation rules continue to apply. |
| Word-break keep-all | Suppress default breaks between adjacent alphanumeric grapheme units, including ordinary CJK ideographic text. |
| Overflow-wrap anywhere and word-break break-word | For an oversized run, allow breaks at extended grapheme boundaries. Count those boundaries for min-content sizing. |
| Overflow-wrap break-word | Use the same emergency boundaries. Calculate min-content from ordinary opportunities. |
| White-space nowrap and pre | Disable soft wrapping within the style scope. Preserved segment breaks, supported Unicode separators and HTML br still force a new line. |

Within a text item its own computed values control wrapping. At a boundary
between differently styled text items, the common inline ancestor supplies the
white-space policy and the preceding text supplies word-break and
overflow-wrap. The collapsing space honors AM6's original whitespace policy.
Pre-wrap retains hanging spaces and break-spaces allows one break after each
preserved space or tab. Atomic boundaries keep the existing Layout policy.

Layout prefers ordinary breaks. A run that exceeds an empty line and has no
permitted emergency boundary overflows as a unit. A single oversized
grapheme also overflows as a unit. Content advances even at zero width.

The internal layout-inline-breaks snapshot records possible and selected
boundaries by token ordinal and byte offset in the normalized token.
Selected entries include the zero-based line index. Its independent version
preserves the layout-inline-lines geometry snapshot contract.

The default Unicode rules use unicode-linebreak 0.1.5 (Unicode 15.0).
The emergency boundary floor uses extended grapheme clusters from
unicode-segmentation 1.12.0 (Unicode 16.0). See
[CSS Text 3 §§5 and 6.2](https://www.w3.org/TR/css-text-3/#line-breaking),
[UAX #14 revision 49 §6](https://www.unicode.org/reports/tr14/tr14-49.html#Algorithm),
and [UAX #29 revision 45 §3](https://www.unicode.org/reports/tr29/tr29-45.html#Grapheme_Cluster_Boundaries).

Deferred behavior includes automatic and discretionary hyphenation, full
word-break class remapping, dictionary-based segmentation, language-tailored
CJK punctuation, complex-script shaping and emoji presentation. AM6 normalization of form feed
as whitespace precedes Unicode analysis. The
boundary floor keeps extended emoji sequences intact. Consecutive segments
from the same text source use joined measurement and painting when their
opportunity stays on the line. Contextual shaping across selected breaks
remains deferred. Native text controls
retain their existing editing and wrapping pipeline.
