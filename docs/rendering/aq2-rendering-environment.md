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
| Page margins | Optional finite signed CSS-pixel distances on the print context, independently available from the box. |
| Orientation | Portrait when height is at least width, including a square or 0 × 0. Otherwise landscape. |
| Resolution | For the current square-pixel screen model, the DPR in dppx. Printer resolution is unavailable. |
| Color | Optional minimum bits per color component. Zero indicates non-color. The screen adapter has no reliable color-depth input and reports unavailable. |

The viewport always has its own orientation. Screen media dimensions use the
outer viewport including scrollbars. Print media dimensions and orientation
use the supplied page box. Both are unavailable for print without a box.
Supplied margins are carried as print context facts. The query projection
uses the page box. See [AQ8](aq8-print-page-context.md) for the page area,
authored declarations and physical sheet boundaries.

See [Media Queries 4 media types](https://www.w3.org/TR/mediaqueries-4/#media-types),
[width](https://www.w3.org/TR/mediaqueries-4/#width),
[height](https://www.w3.org/TR/mediaqueries-4/#height),
[orientation](https://www.w3.org/TR/mediaqueries-4/#orientation),
[resolution](https://www.w3.org/TR/mediaqueries-4/#resolution) and
[color](https://www.w3.org/TR/mediaqueries-4/#color),
[CSSOM View §4](https://www.w3.org/TR/cssom-view-1/#dom-window-devicepixelratio)
and [CSS Paged Media §3](https://www.w3.org/TR/css-page-3/#page-model).

## Generation and invalidation

For an ordinary document frame, Tab calls `view::prepare_screen_environment`.
It reads the available rectangle after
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
The crate-private `PageState::update_frame_environment` entry accepts supplied
print facts as an optional validated width/height pair and an independently
optional validated four-side margin tuple. Print output remains deferred.

A new document starts unestablished at generation zero. First establishment
advances to one. Each update compares all effective inputs together at their
finite `f32` precision with signed zero normalized. A no-op preserves the
generation, last change and outstanding work. Changing multiple facts advances
once. Same-document publication and pending navigation preserve the current
facts. Navigation reset and full document replacement clear them. The retained
identity domain and document stamps remain necessary across these boundaries.

Before Style preparation, Browser compares both retained CSS artifacts with
the incoming projection. A rejected projection marks Style dirty. CSS owns
the compatibility checks and can conservatively bind a media-dependent
collection to all projected facts. Fixing an incompatible environment before
a successful restyle can restore compatibility with the cached pair. Its
environment reason clears independently of pending DOM and stylesheet work.

Viewport size changes mark viewport Layout and downstream Paint. The aggregate
Layout input generation distinguishes 639.875 and 640.125 CSS pixels even
when they share the same quantized [AC6 width key](ac6-retained-layout-artifact-foundation.md).
Medium, page-box and page-margin changes conservatively request document
Layout and Paint. A margin-only change preserves CSS compatibility.
A supplied print box can change active CSS. The box and margins also supply
the [single-page Layout area](aq9-single-page-print-output.md). CSS viewport
declarations retain their print fallback because that used area is not a CSS
viewport-unit basis yet. On DPR and atlas-capacity changes, document Layout
remeasures text and Paint refreshes the output. These changes advance the
text-measurement generation once per update. Atlas-only changes preserve the
CSS environment generation. A color change triggers downstream work according
to CSS compatibility and computed impact. Independent dirty reasons survive
Style settlement.

Browser plans and hands off artifact reuse using the same stored-key checks.
GFX still measures the actual client width and Paint replay requires actual
Layout reuse. The settled document repaint takes precedence over viewport
repaint. Paired frame recording validates the current environment generation
and both keys. A recorded observation also passes the document, settlement
and accepted-output checks.

Invalid dimensions, invalid DPR and nonfinite margins fail validation.
Counter exhaustion rejects the update before committing any part. The view
reports follow-up required without scheduling a retry loop. A failed style
attempt retains the installed facts and pending requests. Repeating the same
inputs can complete the work without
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

The first establishment records `initial`. Later changes list width, height,
DPR, medium, page box, page margins, color, continuous viewport orientation
and media orientation in that order, omitting unchanged fields. A print box
can change media orientation at an unchanged continuous viewport. A print
snapshot also reports `page-margins-css-px` immediately after the page box,
with top, right, bottom and left values or an unavailable marker.

The work plan and frame trace report whether the update changed inputs,
preserved pending work for retry, or was a clean no-op. The pending summary
merges a fixed set of causes until paired recording, including atlas capacity.
The frame trace gives the planned downstream actions, actual artifact actions
and executed repaint scope. The retained snapshot keeps the last effective CSS
transition. All three diagnostics are passive and bounded. Existing assembly
observations retain their structured fields.

## Deferred consumers

CSS owns query parsing, internal rule activation and dependency classification.
[Classic viewport lengths](../css/aq5-viewport-units.md) use the outer screen
size. Font atlas capacity affects measurement identity separately from CSS
environment identity. Nonblank HTML stylesheet media attributes remain deferred.
[AQ7](aq7-responsive-images.md) uses the validated environment for responsive
image reselection before Style preparation. AQ9 integrates the used page area
and AN9 fragment output for a single page. Multi-page pagination, complete
print rendering, device emulation and independent visual viewports remain
deferred.
