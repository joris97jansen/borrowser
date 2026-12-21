# AQ2 rendering environment (#1207)

Browser owns a document's current target facts in `RetainedRenderState`.
The [AQ1 contract](aq1-responsive-rendering-contract.md) describes the
broader responsive pipeline. AQ2 establishes the facts and their retained
lifetime. [AQ4](../css/aq4-media-query-evaluation.md) consumes these facts in CSS.

## Environment fields

| Fact | Meaning |
| --- | --- |
| Continuous viewport | Finite nonnegative width and height in CSS pixels. A known zero stays zero. |
| Device pixel ratio (DPR) | Finite positive device pixels per CSS pixel at the effective scale. |
| Medium | Screen or print. `all` is a query type. |
| Page box | Optional validated CSS pixel dimensions on a print target. Selecting print alone supplies no page box. |
| Orientation | Portrait when height is at least width, including a square or 0 × 0. Otherwise landscape. |
| Resolution | For the current square-pixel screen model, the DPR in dppx. Printer resolution is unavailable. |
| Color | Optional minimum bits per color component. Zero indicates non-color. The screen adapter has no reliable color-depth input and reports unavailable. |

The viewport always has its own orientation. Screen media dimensions use the
outer viewport including scrollbars. Print media dimensions and orientation
use the supplied page box. Both are unavailable for print without a box.
Page area, margins and physical sheet dimensions are separate concerns.

See [Media Queries 4 media types](https://www.w3.org/TR/mediaqueries-4/#media-types),
[width](https://www.w3.org/TR/mediaqueries-4/#width),
[height](https://www.w3.org/TR/mediaqueries-4/#height),
[orientation](https://www.w3.org/TR/mediaqueries-4/#orientation),
[resolution](https://www.w3.org/TR/mediaqueries-4/#resolution) and
[color](https://www.w3.org/TR/mediaqueries-4/#color),
[CSSOM View §4](https://www.w3.org/TR/cssom-view-1/#dom-window-devicepixelratio)
and [CSS Paged Media §3](https://www.w3.org/TR/css-page-3/#page-model).

## Generation and invalidation

For a document frame, `view::content` reads the available rectangle after
the shell has allocated its chrome and before the central panel opens the
scroll area. One logical egui point corresponds to one CSS pixel. The
rectangle's edges already have egui's 1/32-point rounding. A finite,
overcommitted panel leaves zero space on the affected axis. GFX still
measures the client width for Layout. Neither the scrollable extent nor the
minimum content height sets the viewport height. For example, a 640 × 180
window with 32 points of chrome and a 10-point solid vertical scrollbar
has a 640 × 148 viewport and a 630-point client width.

The effective pixels per point include egui zoom and native scale. At DPR 2,
a 640 CSS pixel viewport still measures 640 CSS pixels. Visual pinch scale
and image density are independent. Screen frames establish the screen target.
An explicit Browser update can supply print facts without starting print output.

A new document starts unestablished at generation zero. First establishment
advances to one. Each update compares all effective inputs together at their
finite `f32` precision with signed zero normalized. A no-op preserves the
generation, last change and outstanding work. Changing multiple facts advances
once. Same-document publication and pending navigation preserve the current
facts. Navigation reset and full document replacement clear them. The retained
identity domain and document stamps remain necessary across these boundaries.

Before style preparation, a transition advances the environment generation,
retained render epoch and aggregate `layout_input_generation` together.
Other retained changes can advance the latter two independently. Browser
merges a single `ViewportChanged` request with pending and retained reasons.
Layout runs conservatively and Paint follows the actual Layout result.
A document repaint still takes precedence. CSS marks a media-dependent
collection with its applicable facts. A changed projection makes incompatible
artifacts stale even when the typed Style dirty summary is false. Fixed styles
remain reusable. Both frame traces use the successful Style artifact action.

For example, 639.875 and 640.125 CSS pixels share the same quantized
[AC6 width key](ac6-retained-layout-artifact-foundation.md). The aggregate
generation distinguishes them. A height, DPR, medium, page box or color
change at fixed width gets the same protection. An observed frame must also
carry the current environment generation and pass the existing artifact,
document, settlement and output checks.

Invalid dimensions, invalid DPR and exhausted counters reject the update
before committing any part. The view reports follow-up required without
scheduling a retry loop. A failed style attempt retains the installed facts
and pending requests. Repeating the same inputs can complete the work without
advancing the generation again. Browser consumes requests only after recording
a coherent Layout and Paint pair. A discarded output or a new follow-up still
prevents final frame acceptance.

## Debug snapshots

Version 2 of the internal retained render snapshot supersedes the version 1
header in [AC1](ac1-retained-render-state-runtime-contract.md). The section
after `has-dom` starts as `environment: unestablished generation=0`.
For a screen whose height changed on its second update, the section reads

```text
environment: generation=2
  viewport: continuous-css-px 640x500 orientation=landscape
  dpr: 1
  medium: screen basis=viewport orientation=landscape
  page-box-css-px: unavailable
  resolution-dppx: 1
  color-bits: unavailable
  changed: height
```

The first establishment records `initial`. Later changes list only affected
fields in width, height, DPR, medium, page-box and color order. Reading the
snapshot is passive. Only one fixed-size transition record is retained.
Use the adjacent dirty reasons, keys and counters to check reuse. The
execution trace, work-plan and assembly formats retain their own versions.

## Deferred consumers

CSS owns query parsing, internal rule activation and dependency classification.
[Classic viewport lengths](../css/aq5-viewport-units.md) use the outer screen
size. Font atlas capacity affects measurement identity separately from CSS
environment identity. Nonblank HTML stylesheet media attributes remain deferred. Image
selection still uses its existing fixed DPR and AK4 acquisition and
presentation rules. Responsive reselection, page constraints beyond the
page box, fragmentation, print rendering, device emulation and independent
visual viewports remain outside this foundation.
