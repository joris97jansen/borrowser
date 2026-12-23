# AK10 Image and static media closeout

Issue #1151 covers the static subset of Milestone AK (#97) at base
`6678d03672a3a90f75ad499ad974cc95da0f4dc5`. This document records the
behavior a candidate must demonstrate. Local and hosted results belong to
the source-bound qualification record. Administrative closure and the
conditional CSS decision remain outstanding.

## From discovery to an accepted frame

[AK1 ownership](ak1-image-media-resource-loading-contract.md) puts document
publication, invalidation, attachment and retention in Browser.
[AK2 HTML discovery](ak2-html-image-candidate-discovery.md) records owners in document
order. AH resolves relative URLs against the active base. The first eligible
base wins in the fixture. Current discovery can change while an existing
attachment retains its frozen request. Replacement and navigation invalidate
stale ownership.

[AK3 selection](ak3-static-image-candidate-selection.md) uses DPR 1 and
keeps the first equal density. It prefers the lowest eligible density at or
above the target, otherwise the largest. An eligible src can participate as
a 1x fallback. Only preceding picture sources participate, with a restricted
PNG/JPEG type gate and unconditional media. A selected address failure gives
no general retry permission. A responsive-only winner can acquire bytes.
Only a direct img src winner or eligible video poster independently enables
decode and drawing. Compatible sharing can provide density-corrected natural
dimensions to a suppressed owner.

[AK4 Fetch](ak4-image-fetch-results.md) preserves the issued URL, entered
redirects, selected final response, HTTP status, progress and terminal
failure through AI. Fragments stay in address identity and leave the wire
path. A complete HTTP error body can be usable. Null bodies, partial
representations and incomplete delivery cannot supply a usable prefix.
[AK5 decoding](ak5-image-decoding.md) gives XML MIME declarations precedence
over signatures. Supported static PNG and restricted 8-bit Huffman JPEG
(baseline or progressive, grayscale or supported YCbCr) produce checked
RGBA. Unsupported formats and structural corruption are recoverable.
JPEG entropy recovery depends on the backend.

[AK6 intrinsic evidence](ak6-image-intrinsic-metadata.md) separates raster
dimensions and ratio from per-owner density and attribute hints. A selected
picture source with either dimension can supply both hint axes. CSS owns
cascade and computed values, including author overrides of presentational
hints. [AK7 Layout](ak7-image-replaced-element-sizing.md) consumes these
inputs. In normal flow the natural ratio can replace an authored ratio.
Without usable dimensions or ratio the independent defaults are 300 and
150 CSS pixels. A definite percentage height basis is still required.
Flex participation is limited.

[AK8 Paint](ak8-image-painting.md) draws an ordinary ready image across
its content box, including stretching. Clipping preserves the destination
and UVs. Failed images have a limited placeholder. [AK9 static media](ak9-static-media-and-posters.md)
centers and contains a ready poster and leaves unavailable poster content
transparent. An existing media src, even empty, shadows child alternatives.
Sources and tracks are classified without playback requests. No-UI audio
and fallback children generate no boxes.

## Eight authored cases

Each declaration sits beside its page, independent semantic expectation
and ten-section internal debug golden. The checks use real workers.

| Declaration | Observable contract |
| --- | --- |
| [base-redirect](../../crates/conformance/fixtures/images/base-redirect/page.fixture.json) | First base, relative src, same-listener 302, final fragment and entered wire routes |
| [corrupt](../../crates/conformance/fixtures/images/corrupt/page.fixture.json) | Complete PNG signature alone, PNG selection, structural failure, placeholder |
| [fetch-failure](../../crates/conformance/fixtures/images/fetch-failure/page.fixture.json) | Short fixed-length prefix, malformed response, zero retained bytes, 80 × 150 fallback and drawn sibling |
| [jpeg-http-error](../../crates/conformance/fixtures/images/jpeg-http-error/page.fixture.json) | Complete 404 JPEG, 7 × 3 raster and 70 × 45 fill |
| [media](../../crates/conformance/fixtures/images/media/page.fixture.json) | 100 × 50 contained poster at y offset 25, transparent failed poster, shadowing and deferred media |
| [responsive](../../crates/conformance/fixtures/images/responsive/page.fixture.json) | Shared srcset winner at 2x, 1.5 × 0.5 natural size, picture gates, width hint and dormant acquisition |
| [simple-png](../../crates/conformance/fixtures/images/simple-png/page.fixture.json) | Relative src, shared PNG, HTML hints, CSS override from 90 × 45 pending to 90 × 30 ready, clip and authored CSS URL |
| [unsupported](../../crates/conformance/fixtures/images/unsupported/page.fixture.json) | GIF signature, unsupported format, alt presence and independent fallback |

## Qualification and bounds

See [AG6 discovery](../conformance/ag6-fixture-discovery-and-metadata.md),
[AG8 reports](../conformance/ag8-deterministic-reporting-and-suites.md)
and the [harness](../../crates/conformance/README.md). Run
`borrowser-conformance --suite images` or append an exact ID.
Require eight local passes and verified cleanup. The comparison invocation
`borrowser-conformance --compare --suite images` should return 3 with
eight incomplete reference cases and no captured documents. Native
Chromium image parity is unsupported. AJ receipts cover a different suite.

The [driver](../../crates/conformance/src/images/execute.rs) waits past
AJ settlement for terminal image work and observes retained replay in the
same egui context. The [observer](../../crates/conformance/src/images/observe.rs)
checks the ordered discovery and selection rows against current declarations
and the attachment rows against the accepted owners. Poster-only pages have
zero ordinary image declarations. The golden retains the complete redacted
producer traces, including both sizing passes for the gated case, paint in
viewport points and the retrieval capability of deferred media. An explicit
500px body width fixes the containing width for these examples.

Each drawn image requires two indexed triangles covering its destination,
matching texture, UVs, tint and clip. The failed poster has no decoration,
so its content must remain clear over the page background. The observer
also checks the actual fallback shapes for failed ordinary images. Passive
rereads and retained replay must agree before the ten sections are compared. No live listener authority,
credentials, raw response bytes, texture handles or decoder messages belong
in reports. These snapshots are internal regression contracts.

Metadata ingestion caps targets at eight, response routes at three and
individual bodies at 4 KiB. Including HTML, the limits are four routes,
12 KiB of bodies, three requests, four seconds for a case and
two for retirement within a shared 75 seconds. The owner disconnects the
Tab and joins its decoder and dispatchers. Fetch terminal accounting and
producer closure cover detached requests. Unresolved cleanup stops publication.
Production ceilings remain 4,096 attachments, 128 operations, four transfers,
20 MiB per body, 96 MiB acquisition pool, one outstanding decode, 8,192
per axis, 16,777,216 pixels, 64 MiB final RGBA, 288 MiB modeled decoder
work and 128 MiB retained logical pixels.

Require package tests, feature-on and default Browser coverage, CSS property
acceptance, formatting, Clippy, documentation checks and the hosted package,
native, workspace, release and final qualification gates. This source
inventory makes no claim that those runs have passed.

## Conditional CSS criterion and remaining work

The candidate's [35 properties](../../crates/css/src/properties/types.rs)
and [computed values](../../crates/css/src/computed/value.rs) have no
effective image producer. The [property acceptance test](../../crates/css/src/resource_references/tests.rs)
checks URL rejection across that set. [Authored URL discovery](../../crates/browser/src/page/css_resources.rs)
can still resolve an unused background-image declaration. Require explicit
owner acceptance of the empty effective subset under AK1 §8 before milestone
closure. If a producer appears, require effective discovery and loading
evidence. A nonempty feature requirement needs separately scoped work.

The [gap tracker](../engine-feature-gap-tracker.md) retains these boundaries.

- AP owns paint fidelity, full object-fit and object-position, background-image
  painting, gradients, image-set and cross-fade. Broader codecs, SVG image
  rendering and animated image playback remain open.
- AQ owns full responsive srcset, width descriptors, sizes and media-query
  evaluation for picture.
- AT owns general image cache and network hardening. Lazy loading, a preload
  scanner and decode priority and scheduling remain open.
- AV owns display lists, GPU texture upload and compositor integration.
  Current egui textures and per-tab reuse have narrower lifetimes.
- A future media platform would own audio/video playback, controls,
  streaming, timed tracks and JavaScript media APIs.
