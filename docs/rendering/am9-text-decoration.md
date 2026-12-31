# AM9 text decoration

AM9 extends the [AA5 underline subset](aa5-text-decoration-rendering-subset.md)
for static horizontal text. Its reference is the [CSS Text Decoration Level 4
Working Draft of 4 May 2022, §§2 and 5](https://www.w3.org/TR/2022/WD-css-text-decor-4-20220504/).

## CSS values

| Property | Supported values | Initial | Inherited |
| --- | --- | --- | --- |
| `text-decoration-line` | `none` or distinct keywords from `underline`, `overline`, `line-through`, `blink` | `none` | No |
| `text-decoration-color` | The registered CSS color subset and `currentcolor` | `currentcolor` | No |
| `text-decoration-style` | `solid`, `double` | `solid` | No |
| `text-decoration-thickness` | `auto`, `from-font`, nonnegative length or percentage | `auto` | No |
| `text-underline-offset` | `auto`, signed length or percentage | `auto` | Yes |
| `text-underline-position` | `auto`, `from-font`, `under` | `auto` | Yes |

Lengths use the shared CSS subset of pixels, viewport units and unitless zero.
Percentages remain relative in computed style. Duplicate line keywords,
combinations with `none`, and unsupported values reject the declaration.
`blink` has no visual effect, including when mixed with visible line keywords.
The registry classifies the six longhands as paint-affecting. A paint refresh
uses Layout's fragment projection with the current computed styles.

## Layout propagation and metrics

A formatting host or ordinary inline box introduces a decoration origin when
its computed line set contains a visible line. Each subsequent inline descendant
carries that origin through the current formatting context. Text boxes borrow
their parent's style and carry the active origins on their fragments.
`none` suppresses a local origin. Descendants can add an independent origin,
including another stroke of the same kind. The origin resolves `currentcolor`,
the stroke style, the thickness and the positions before they reach Paint.
Descendant declarations cannot recolor or resize those strokes.

Origins share their resolved metadata across fragments. A soft wrap or a
forced break creates a new baseline while the origin continues across both
lines. Each stroke spans the final advance of its own visible text fragment,
including internal spaces. Collapsed line-edge spaces generate no stroke.
Ordinary inline boundaries preserve the active origins. Atomic inline boxes
and replaced elements interrupt the span. An inline block can introduce its
own decoration inside its own formatting context. Out-of-flow descendants
also start their own layout contexts.

Layout queries the origin's font metrics through `TextMeasurer`. A static font
inventory supplies the selected face's OpenType metrics when available. The
screen measurer uses the shared deterministic fallback metrics. Both `auto`
and `from-font` thickness use the available underline thickness. Explicit
percentages use the origin's font size. Layout floors each stroke at one CSS
pixel. In horizontal text, `auto` uses the font's underline position below the
alphabetic baseline when the offset is automatic. An explicit offset for
`auto` starts at the baseline. `from-font` uses the selected face's underline
position as its origin when the font supplies one. Without that metric it
follows `auto`. For `under`, the offset starts at the font descent edge. Overline
starts at the font ascent edge, and line-through centers on half the x-height.
Double lines use two equal strokes with a gap of one stroke width.

## Paint and inspection

Paint combines each visible stroke's baseline-relative offset with the final
fragment baseline and horizontal position. Underline strokes come first,
then overline strokes, then text, then line-through strokes. Outer origins
paint first within each group. Stacking slots route the strokes with the
same run as its text. Immediate output and semantic debug output use the
same stroke rectangles, clipping and translations. Each paint artifact has a
budget of 65,536 decoration strokes. When the remaining budget cannot hold a
fragment's complete set of strokes, Paint emits the text and skips decorations
for that fragment and those that follow in construction order. The paint
snapshots report truncation.

The inline line snapshot shows the origin box, line, style, color, thickness
and baseline offset. Paint input and operation snapshots show the origin and
resulting rectangle for each visible stroke. These are internal regression
contracts.

## Remaining scope

See the [feature gap tracker](../engine-feature-gap-tracker.md) for shorthand,
other stroke styles and units, skip-ink, and wider propagation and typography
behavior. Decoration spans use text fragments within one formatting context.
They do not continue across ordinary inline border or padding, preserved
line-edge spacing may still be decorated, and the engine does not adjust a
stroke's vertical position for descendant glyph ink.
