# AQ5 — Classic viewport lengths (#1210)

## Screen values

Browser supplies the [typed environment](../rendering/aq2-rendering-environment.md)
before the scroll area. CSS uses its outer screen dimensions in CSS pixels.
Each classic unit represents one percent of its reference dimension.

| Unit | Reference dimension |
|---|---|
| `vw` | Viewport width |
| `vh` | Viewport height |
| `vmin` | Smaller of width and height |
| `vmax` | Larger of width and height |

At 800 × 600, 10vw
is 80px, 10vh is 60px, 10vmin is 60px and 10vmax is 80px. Rotation exchanges
the first two results. DPR and the client width after incidental scrollbars
do not scale the numbers. A known zero dimension is valid.

The screen represents the large viewport of
[CSS Values 4 §6.1.2, March 2024](https://www.w3.org/TR/2024/WD-css-values-4-20240312/#viewport-relative-lengths).
Root scrollbar reservation and separate browser UI viewport models remain
deferred. Unsupported units are svw, svh, svmin, svmax, lvw, lvh, lvmin,
lvmax, dvw, dvh, dvmin and dvmax. CSS rejects the entire affected declaration,
including every component of an unsupported outline shorthand.

## Admission and fallback

Accept classic units in the four physical margins, paddings and border
widths, outline-width and outline, font-size, width, height, min-width and
max-width. Decode identifier escapes and match the complete unit ignoring
ASCII case. Only margins permit negative lengths. Check the sign before
scaling. Preserve signed zero, unitless zero, pixels, percentages and
keywords wherever the property already accepts them. The specified plain
kind is length and its conversion is length-to-css-px. Computed lengths are
absolute CSS pixels. Layout retains percentage and used-size resolution.

Without an established environment or a known screen size, omit a viewport
declaration before cascade admission. Print with or without a query box
also uses this fallback. The query box cannot establish the first page area
required by [CSS Paged Media 3 §3](https://www.w3.org/TR/2023/WD-css-page-3-20230914/#page-model).
Earlier valid declarations or normal defaults apply. AF5 distinguishes the
four reasons, while AF6 shows admitted candidates and winners. Restoration
of screen facts allows admission again. Standalone normalization of an
already admitted viewport length without a basis reports a typed error.

Select the axis or extremum before multiplying by the signed coefficient
in f64. Nonfinite results or magnitudes beyond finite f32 cause the S5
range error. Keep pending work for retry and publish no stale frame.
There is no second cascade. This is a limitation relative to the closest
supported value rule in [CSS Values 4 §5](https://www.w3.org/TR/2024/WD-css-values-4-20240312/#numeric-types).
For representable viewport results bound geometry to 16,777,216 CSS px
in magnitude, allowing signed margins, and font size to 0–1024 CSS px.
This leaves headroom for paired edges and outline expansion. Recompute
from the original coefficient on resize. Existing px values keep their range.

## Retention and observation

[AQ4](aq4-media-query-evaluation.md) still checks all relevant media facts.
Otherwise, valid viewport candidates bind collection or inline eligibility
to screen availability or the precise unavailable reason. Effective winners
bind document reuse to exact screen dimensions, including fractional and
height-only changes. Both resolved and computed prefixes must be compatible.
The pass-local cache uses a single basis and includes parent provenance.
A losing candidate alone does not require recomputation between available
screen sizes. Initial values, fixed overrides and image hints clear dependency.
Direct winners including 0vw set the property bit. Implicit inheritance,
explicit inherit and inherited unset take the parent's computed value and bit.

AD7 classifies pixel changes. Width and font size require Layout and Paint,
outline width alone requires Paint. Equal-pixel font dependency changes also
require Layout because actual font admission may differ. Other equal-pixel
dependency changes update provenance without visual impact. Independent
viewport work remains pending. Browser accepts only coherent frame evidence.

The version 1 internal viewport-resolution observation lists the first 128
effective properties in document and registry order with total and truncation.
Direct entries include coefficient, unit, basis and bounding. Inherited
entries identify the parent. Both include pixels, dependency and impact.
Capture, retained copies and the 64 KiB writer report diagnostic failures
independently of style. A failed copy leaves the original observation and
AD7 comparison intact. Browser inspection reads only current compatible
artifacts. Existing input, work and AF5 limits apply.

## Actual text and controls

Layout suppresses hidden subtrees. CSS still computes their styles. For
participating viewport fonts, GFX uses the same proportional size for
measurement and drawing, including retained replay. The physical budget
is four times the ceiling of max(0.1, points) times pixels per point
(with the product inside the ceiling), plus two pixels, within atlas width.
Reduce an oversized request to an admissible size. A zero request or no
admissible size gives no glyphs and zero advance. Layout preserves this
zero for words, spaces and split prefixes, including inherited viewport
fonts. These fragments contribute no underline width. Logical line height
and computed inheritance remain unchanged. This actual-size adjustment follows
[CSS Fonts 4 §2.5](https://www.w3.org/TR/2026/WD-css-fonts-4-20261203/#font-size-prop).
[AK8 placeholders](../platform/ak8-image-painting.md) keep clipped geometry,
omit unsafe alt text and check Loading or Error status independently.
Missing has no status.

Scale or atlas changes refresh measurement identity. Focused controls use
current Layout dimensions before scrolling and drawing. Painted fragments
supply interaction positions. Textarea wrapping, preferred column and UTF-8
hit maps follow exact current metrics. Ordered keyboard events leave the
input lock before shaping or consulting fonts.

No new media-query units, logical axes, CSS math, custom properties, image
acquisition, responsive image sizes, device simulation, pagination, container
queries, scripting APIs or general responsive scheduler are implied.
