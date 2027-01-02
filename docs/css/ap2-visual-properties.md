# AP2 CSS visual properties

[Issue #1195](https://github.com/joris97jansen/borrowser/issues/1195) implements
the CSS inputs for the [AP paint architecture](../rendering/ap1-paint-fidelity-architecture-contract.md).
The AD registry defines supported longhands, their initial and inheritance
behavior, and invalidation impact. The specified-value parser consumes CSS
syntax tokens. Shorthands expand into ordinary longhand cascade candidates
with the original source, priority and importance. A rejected component
invalidates the entire shorthand. CSS-wide keywords follow the ordinary
longhand defaulting rules.

## Computed inputs

| Family | Supported CSS subset |
| --- | --- |
| Backgrounds | `background-color` and comma-separated `background-image`, `background-repeat`, `background-position`, `background-size`, `background-origin`, `background-clip` and `background-attachment` lists. `background` supports those components per layer, position followed by optional `/` size, one or two box keywords in encounter order, and color only in the final layer. An omitted component resets to its layer initial value. |
| Physical borders | Side width, color and style longhands, their four-side shorthands, the four physical side shorthands, and `border`. Width accepts nonnegative lengths and the `thin`, `medium`, `thick` keywords at 1, 3 and 5 CSS px. Default width is `medium`, default style is `none`, and default color is `currentcolor`. The computed width is zero for `none` or `hidden`. CSS provides all physical style keywords. |
| Corners | Four physical radius longhands with one or two nonnegative length-percentage values. `border-radius` expands one to four values on each side of an optional slash. The pair is horizontal and vertical, with percentages preserved for the border box dimensions. |
| Shadows | Ordered `box-shadow` and inherited `text-shadow` lists with signed offsets, optional nonnegative blur, and optional color. Box shadows additionally accept signed spread and `inset`. Missing color defaults to `currentcolor`. |
| Opacity and transforms | `opacity` accepts numbers and percentages and clamps to the unit interval. `transform` supports ordered 2D matrix, translate, scale, rotate and skew functions and their applicable axis forms. `transform-origin` supplies a 2D position and defaults to the center of the reference box. |
| Filters | Ordered `blur()`, `brightness()`, `contrast()`, `grayscale()` and `opacity()` with their optional default arguments. Grayscale and filter opacity clamp above one. `none` represents an empty effect list. |
| Clipping | Background origin and clip support the physical `border-box`, `padding-box` and `content-box`. CSS retains the existing `overflow` input and its Layout-facing classification. Rounded geometry and application of clips follow AP5 and AP9. |

Background position and transform origin accept one or two values with physical
edge keywords, `center`, lengths and percentages. Background repeat accepts
`repeat`, `no-repeat`, `round`, `space`, `repeat-x` and `repeat-y`. Sizes accept
`auto`, nonnegative length-percentages, `cover` and `contain`. Attachment
accepts `scroll`, `fixed` and `local`; AP3 defines the available scroll and
viewport geometry. The background longhand lists keep their own lengths until
the image list establishes how many layers are used. Geometry-dependent
percentages remain typed. Lengths use the current CSS px, unitless zero and
viewport unit subset. The existing viewport dependency path resolves
viewport lengths, including nested lengths. New effect lengths and percentages
use the finite geometry cap. Absolute border widths retain the existing CSS px
scalar range. Device-pixel border width snapping is deferred.

`background-image` supports `none`, quoted and unquoted `url()`, and linear
and repeating linear gradients. A winning stylesheet URL carries its CSS
stylesheet source identity. An inline URL uses the document base. Explicit
inheritance preserves the winning source. Runtime resolves the URL and manages
resource readiness under AP4. Computed style snapshots redact the URL payload.
Linear gradients support an angle or physical `to` direction, at least two
color stops, and up to two positions for each stop. Omitted stop positions and
corner direction remain available for use with the resolved paint area.
`currentcolor` stays typed through inheritance so a child can use its own text
color for a shadow, gradient or explicitly inherited decoration.

[CSS Backgrounds and Borders 3 §§2–4 and 6.1](https://www.w3.org/TR/2024/CRD-css-backgrounds-3-20240311/#backgrounds) ·
[CSS Images 3 §3](https://www.w3.org/TR/2023/CRD-css-images-3-20231218/#gradients) ·
[CSS Images 4 §3](https://www.w3.org/TR/css-images-4/#gradients) ·
[CSS Color 4 §§3.3 and 15.5](https://www.w3.org/TR/css-color-4/#resolving-other-colors) ·
[CSS Text Decoration 3 §4](https://www.w3.org/TR/2022/CRD-css-text-decor-3-20220505/#text-shadow-property) ·
[CSS Transforms 1 §§5–6 and 13](https://www.w3.org/TR/2019/CR-css-transforms-1-20190214/#transform-property) ·
[CSS Transforms 2 §12.1](https://www.w3.org/TR/css-transforms-2/#two-d-transform-functions) ·
[Filter Effects 1 §§5 and 13](https://www.w3.org/TR/2018/WD-filter-effects-1-20181218/#FilterProperty)

## Invalidation and phase handoff

The existing `ComputedStyle` carries visual values alongside box metrics,
resolved background color and physical border sides. Layout uses the computed
widths and existing overflow input. GFX's existing rectangular border drawing
uses the supported solid style. AP3–AP9 consume the new inputs for layer
placement, non-solid borders and visual effects.

CSS metadata distinguishes paint clips from layout overflow clipping.
Backgrounds, corner radii, shadows and transform origin classify as paint
changes. Opacity also affects stacking order and carries a future compositor
flag. Transforms conservatively affect placement, paint order and overflow. Filters
conservatively affect layout because of containing-block participation.
Transform, filter, opacity and transform-origin metadata identify effect changes
and future compositor relevance. Browser consumes CSS's existing computed
invalidation projection. The retained Browser regression exercises opacity
through stylesheet matching and frame preparation and proves that Paint is
invalidated while Layout is reused.

## Deferred values

Radial, repeating radial and conic gradients, separate interpolation hints,
advanced interpolation color spaces, `image-set()`, `cross-fade()`, `image()`,
`element()` and URL modifiers remain deferred. Unsupported image functions
reject the declaration with CSS's `unsupported-function` result. Functional
sRGB input is tracked in [#1491](https://github.com/joris97jansen/borrowser/issues/1491).
Other deferred inputs include longer edge-offset background positions,
logical direction keywords, `background-clip: text`, border images, other
units and math functions, 3D transforms, additional filter functions and
URL-backed filters, `clip-path`, masks and split-axis `overflow`. AP4 and AP9
track the paint integration and scope for image, clipping and mask features.
