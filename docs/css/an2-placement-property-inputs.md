# AN2 CSS inputs for placement and fragmentation

CSS registers these longhands in the [AD4 property registry](ad4-css-property-registry-longhand-metadata.md).
The table describes the supported specified and computed values. Every
longhand below is non-inherited by default. The shared cascade handles
`initial`, `inherit`, and `unset`. An invalid declaration falls back to
the next eligible winner or the property's ordinary default.

| Longhands | Supported values | Initial value | CSS invalidation impact |
| --- | --- | --- | --- |
| `position` | `static`, `relative`, `absolute`, `fixed`, `sticky` | `static` | Layout, Paint, paint order, overflow/clip |
| `top`, `right`, `bottom`, `left` | `auto`, signed lengths and percentages | `auto` | Layout, Paint, overflow/clip |
| `z-index` | `auto` or integer in the engine's signed 32-bit range | `auto` | Layout, Paint, paint order (conservative) |
| `float` | `none`, `left`, `right` | `none` | Layout, Paint, paint order |
| `clear` | `none`, `left`, `right`, `both` | `none` | Layout, Paint |
| `break-before`, `break-after` | `auto`, `avoid`, `avoid-page`, `page`, `left`, `right`, `recto`, `verso`, `avoid-column`, `column` | `auto` | Layout, Paint, fragmentation |
| `break-inside` | `auto`, `avoid`, `avoid-page`, `avoid-column` | `auto` | Layout, Paint, fragmentation |

Insets use the existing CSS length subset, including px, unitless zero, and
viewport units when a CSS viewport is available. The computed inset holds
`auto`, a normalized CSS pixel length, or a percentage that Layout resolves
against the applicable geometry. The `inset` shorthand accepts one to four
values in top/right/bottom/left order and repeats omitted values like
`margin`. CSS rejects the entire shorthand when any value fails or a required
viewport is unavailable. See [CSS Positioned Layout Level 3 §3](https://www.w3.org/TR/2025/WD-css-position-3-20251007/#insets).

The computed `float` is `none` for `absolute` and `fixed` positioning
when the element generates a box. Otherwise, `float` and `clear` preserve
the cascaded keyword. Display blockification for floats remains part of
the follow-on float work. See [CSS 2.2 §§9.5 and 9.7](https://www.w3.org/TR/CSS22/visuren.html#float-position).

CSS expands `page-break-before` and `page-break-after` into their canonical
longhands. `always` maps to `page`; `auto`, `avoid`, `left`, and
`right` keep their meaning. `page-break-inside` accepts `auto` and
`avoid`. The expanded longhands compete with directly authored ones using
the same origin, importance, specificity, and order. The break controls
preserve their keywords independently of the current medium. See
[CSS Fragmentation Level 3 §§3.1–3.4](https://www.w3.org/TR/css-break-3/#breaking-controls).

Layout can consume these values through `ComputedStyle`. Paint's existing
AB3 stacking path consumes Layout's positioning scheme and the computed
`z-index` from its Layout box. The AD7 impact projection sends changes to
these inputs through the retained Layout path. Fragmentation has an explicit
flag in CSS and projects to layout-affecting work through the existing
Browser interface.
[AN1 placement contract](../rendering/an1-positioning-floats-fragmentation-contract.md) ·
[AD7 invalidation contract](ad7-css-owned-invalidation-impact-classification.md)

Logical insets and logical float/clear keywords require direction and
writing-mode support. Region break values, newer break grammars outside
Level 3, inset functions such as `calc()` and `anchor()`, and lengths
outside the existing CSS subset are deferred. Layout resolves these insets
for [supported relative boxes](../rendering/an4-relative-positioning.md).
Absolute, fixed, sticky and float placement, clearance, and actual
fragmentation are follow-on work. Paint supports the existing positioned integer stacking
subset, including its current limits for automatic fixed/sticky stacking.
[Engine feature gaps](../engine-feature-gap-tracker.md)
