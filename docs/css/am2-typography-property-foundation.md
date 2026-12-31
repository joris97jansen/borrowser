# AM2 CSS typography property foundation

[AM2](https://github.com/joris97jansen/borrowser/issues/1163) extends the
[AD4 property registry](ad4-css-property-registry-longhand-metadata.md) with
typed typography inputs. CSS parses declarations, applies cascade and
defaulting, and emits computed values. Layout resolves used line heights
and builds fragments. Paint draws those fragments using Layout's placement
and decoration metadata. The [AM1 contract](../rendering/am1-text-fonts-line-breaking-and-typography-contract.md)
describes the downstream responsibilities for font selection, text processing
and line construction.

| Property | Supported forms | Initial | Inherited |
| --- | --- | --- | --- |
| `font-family` | Comma-separated quoted names, unquoted identifier sequences, and generic keywords. Computation joins unquoted names with spaces and distinguishes quoted names from generic families. | `sans-serif` | Yes |
| `font-size` | The existing nonnegative px and viewport length subset, including unitless zero. Computes to CSS px. | 16px | Yes |
| `font-weight` | `normal`, `bold`, and numbers from 1 through 1000. Computes to a numeric weight. | 400 | Yes |
| `font-style` | `normal`, `italic`, `oblique`. | `normal` | Yes |
| `line-height` | `normal`, nonnegative numbers, px and viewport lengths, and percentages. | `normal` | Yes |
| `white-space` | `normal`, `nowrap`, `pre`, `pre-wrap`, `pre-line`, `break-spaces`. | `normal` | Yes |
| `text-align` | `start`, `end`, `left`, `right`, `center`, `justify`. | `start` | Yes |
| `overflow-wrap` | `normal`, `anywhere`, `break-word`. | `normal` | Yes |
| `word-break` | `normal`, `break-all`, `keep-all`, `break-word`. | `normal` | Yes |
| `text-transform` | `none`, `capitalize`, `uppercase`, `lowercase`. | `none` | Yes |
| `text-decoration-line` | The existing `none` and `underline` subset. | `none` | No |

A percentage line height computes against the element's computed font size.
A child inherits the resulting length. A unitless line height inherits as a
multiplier and Layout evaluates it against the child's own font size.
`normal` uses the normal height supplied by the existing measurement adapter.
The preferred height feeds fragment and strut metrics. Layout anchors the
glyph rectangle and underline to the line baseline using the adapter's normal
metrics. Paint applies the resolved overflow clip to positioned fragments.
The approximate font metrics and baseline rules are refined in [AM8](https://github.com/joris97jansen/borrowser/issues/1169).
Viewport length admission follows the existing CSS viewport policy. Resolved
line heights and used numeric heights are bounded before geometry accumulates.

The [AD7 impact projection](ad7-css-owned-invalidation-impact-classification.md)
routes font metrics and text transform changes to layout and paint. Wrapping
controls and alignment also affect layout and paint. Changing the supported
decoration line affects paint alone. Changing text color affects inherited
style and paint. Underline propagation through boxes is a Layout operation.

Font family, weight and style are available for [AM3 face selection](https://github.com/joris97jansen/borrowser/issues/1164).
[AM6](https://github.com/joris97jansen/borrowser/issues/1167) will apply the
whitespace and transform inputs, [AM7](https://github.com/joris97jansen/borrowser/issues/1168)
will apply the wrapping inputs, and AM8 will apply text alignment. These
keywords are available in computed style before their rendering behavior lands.

The `font` shorthand is deferred because it resets font longhands beyond
this subset and includes system-font syntax. Other deferred inputs include
relative weight, keyword and font-relative sizes, oblique angles, font-relative
line-height units, generic font functions, the expanded `white-space` grammar,
`text-align: match-parent`, phrase-based breaking and compound transforms.
`text-decoration-color`, `text-decoration-style`, `text-decoration-thickness`
and additional decoration lines remain [AM9](https://github.com/joris97jansen/borrowser/issues/1170)
work. The [feature gap tracker](../engine-feature-gap-tracker.md) records
the remaining typography behavior.

Value processing follows [CSS Fonts 4 §2](https://www.w3.org/TR/css-fonts-4/#basic-font-props),
[CSS 2.2 §10.8.1](https://www.w3.org/TR/CSS22/visudet.html#line-height),
[CSS Text 3 §§2–6](https://www.w3.org/TR/css-text-3/#transforming),
[CSS Text 4 §4.1](https://www.w3.org/TR/css-text-4/#white-space-property)
and [CSS Text Decoration 3 §2.1](https://www.w3.org/TR/css-text-decor-3/#text-decoration-line-property)
for the supported subset.
