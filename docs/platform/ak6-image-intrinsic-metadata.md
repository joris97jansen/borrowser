# AK6 image intrinsic metadata (#1147)

A 3 × 1 PNG shared by an `img src` and a selected `picture` candidate at
`2x` has one checked raster and two natural sizes. The first owner gets
3 × 1 CSS pixels and the second gets 1.5 × 0.5 CSS pixels. Both have a
natural aspect ratio of 3:1. Even when the first owner specifies
`width=8 height=6`, its natural ratio stays 3:1.

## Current association

[AK1 §6](ak1-image-media-resource-loading-contract.md) assigns natural
metadata to Browser. The [selection evidence](../../crates/browser/src/page/image_discovery/selection.rs)
identifies the image owner and the winning element, declaration occurrence,
candidate ordinal and selected density. [AK3](ak3-static-image-candidate-selection.md)
uses fixed DPR 1 and its existing static media and MIME subset. Selection
already normalizes an omitted descriptor and a winning img src to 1x.
Width descriptors and source sizes remain deferred.

[Publication](../../crates/browser/src/tab/image/bindings.rs) refreshes the
dimension facts and alternative-text presence on every accepted inventory,
even if [AK4](ak4-image-fetch-results.md) keeps a request's original base,
address and acceptance stamp. Rejected DOM changes leave the accepted facts
in place. A failed reconciliation retires unverifiable associations and
reports inventory failure. An empty accepted inventory is a successful
observation with zero owners.

[Tab::image_intrinsics](../../crates/browser/src/tab/image_intrinsic.rs)
borrows the current inventory in document order. The keys are document-local
owner IDs. Admission checks Tab, active generation, DOM handle and version.
The [resource manager](../../crates/browser/src/resources.rs) checks the
attached operation by ID, generation and epoch. A missing operation or
identity mismatch is an observation error. URL equality cannot substitute
for this association. A pending navigation retains the active view until
activation. Removal and retirement revoke the old association.

## Natural dimensions

For a validated raster of W × H pixels and a finite positive density d,
the intrinsic width and height are W/d and H/d in CSS pixels. Browser
keeps binary64 precision, including fractional and positive subnormal
results. The exact integer pair W:H gives the natural aspect ratio before
division. The view exposes no payloads or texture handles.

| Evidence | Natural dimensions | Natural ratio |
| --- | --- | --- |
| Valid raster, both quotients finite and positive | Both CSS-pixel axes | W:H |
| Valid raster, selected zero density | Neither axis, `ZeroDensity` | W:H |
| Valid raster, either quotient unrepresentable or nonpositive | Neither axis, `ScaleOutOfRange` | W:H |
| No eligible raster | Neither axis, `NoRaster` | Absent |

A selected `0x` retains density zero. When no candidate wins, density is absent.
An unexpected negative or nonfinite density is an observation error.
These rules describe a bounded engine representation. HTML IDL rounding,
EXIF orientation, physical DPI and additional image formats are outside it.

## HTML dimensions and fallback

A selected picture source with **either** dimension attribute supplies both
axes, even if the attribute is empty or invalid. A missing counterpart stays
missing. Otherwise the img supplies both, including when no candidate wins.
The view preserves the dimension element and occurrence independently of
the selected resource. Missing, empty and nonempty alt always refer to the
img. The metadata stores no alternative-text string.

| Unqualified width or height | Authored fact |
| --- | --- |
| Absent or exactly empty | Distinct `Missing` or `Empty` |
| One or more ASCII digits, optional surrounding HTML ASCII whitespace | CSS-pixel hint candidate from 0 through 4,294,967,295 inclusive, leading zeroes allowed |
| Valid integer above that range | `OutOfRange` |
| Whitespace alone, internal spaces, signs, units, decimals, percentages, exponents, trailing junk, non-ASCII digits or whitespace | `Invalid` |

The accepted whitespace characters are tab, LF, form feed, CR and space.
The scanner checks the remaining syntax after numeric overflow. A single
valid attribute supplies only its own axis. Two positive values provide
an exact authored ratio candidate. A zero value remains a valid dimension
and prevents an authored ratio. No axis is inferred.

If natural size is unavailable, the fallback identifies the reason, links
to the same authored candidates and alt presence, and records the absence
of independent numeric default dimensions. The row preserves the detailed
acquisition and decode outcome. A failed image with `width=13 height=7`
therefore has authored 13 and 7 candidates and a 13:7 hint candidate.
It has no decoded width, height or natural ratio.

CSS owns mapping supported hints into declarations, the cascade and
computed sizing. A winning `auto w / h` uses an available natural ratio.
Fallback cannot restore a hint overridden by an author declaration, even
`width: auto`. The [current cascade](../css/af6-cascade-ordering-winner-selection-contract.md)
does not emit these hints. Layout owns used sizes, constraints, default
object sizing and alternative-text presentation. The [existing inline bridge](../../crates/layout/src/inline/replaced.rs)
and [default-size helper](../../crates/layout/src/replaced/size.rs) retain
their transitional behavior. Their 300 × 150 default never becomes raster
evidence. AK7 owns integration with computed values and Layout. AK8 owns
drawing, AK9 media and AK10 dedicated conformance fixtures.

## Decode and presentation

Only a winning img src grants presentation. Operation visibility means
at least one such owner is present. A responsive-only fetch can finish
without starting a decoder. Attached owners can share the validated facts
of a compatible operation without gaining display rights.

| Current state | Validated dimensions for an attached owner |
| --- | --- |
| Unissued, queued, awaiting response, receiving, failed, cancelled or document-aborted | Absent, with the original reason or phase |
| Acquired but dormant, waiting, running or completion still queued | Absent until matching consumption |
| Decoder rejection, invalid shape or length, worker loss | Absent |
| Ready, including a retained texture hidden from presentation | Available |
| Checked decode followed by texture limit, retention limit or UI conversion allocation failure | Available with the separate refusal reason |
| Invisible completion discarded, restart running or restart exhausted | Absent, even if a historical completion recorded a size |

[AK5](ak5-image-decoding.md) validates dimensions and exact RGBA length.
Its accepted output governs even when JPEG decoding recovers entropy
damage. A decoder allocation failure supplies no checked size. UI conversion
failure follows checked success. Complete admitted HTTP 404 and 500 bodies
can decode successfully. No observation retries, starts a request, pumps
the worker, changes retained work or delays AJ9 assembly.

## Resource limits and diagnostics

[AK2](ak2-html-image-candidate-discovery.md) admits at most 16 KiB per
relevant attribute and 10 MiB in aggregate. Publication parses each pair
once and selects it by occurrence in constant time per owner. The 8,192
declarations require at most 128 KiB of fallibly reserved pair storage
at 16 bytes each. Authored facts take at most 64 bytes per owner, or
256 KiB for 4,096 owners. Counting old, staged and next copies with scratch
gives a conservative 896 KiB logical payload bound. Allocator overhead and
container padding are outside this calculation. AK3 record limits, AK4's
16 MiB string/base and 64 MiB request work budgets, and AK5's worker and
pixel budgets remain unchanged.

`image_intrinsic_debug_snapshot` reads the same typed rows. It reports
local owner and source ordinals, presentation eligibility, parsed hints,
density, operation phase, raster disposition, ratio and natural or fallback
outcome. It omits raw authored content, addresses, headers, bodies, decoder
messages, handles and timing. The [shared formatter](../../crates/browser/src/page/image_discovery/debug.rs)
allows 64 rows, 1 KiB of scratch per row and a reserved 1 KiB footer
inside 16 KiB total. The footer accounts for omitted rows and the reason.
This text is internal regression evidence. [Browser regressions](../../crates/browser/src/tab/tests/image_fetch/intrinsic.rs)
exercise parser publication, in-memory delivery, actual decoder work and
passive observation. The current cross-engine comparison surface has no
intrinsic metadata projection.

## Standards references and limits

The relevant HTML sections cover [image processing](https://html.spec.whatwg.org/multipage/images.html#images-processing-model),
[updating the source set](https://html.spec.whatwg.org/multipage/images.html#updating-the-source-set),
[density normalization](https://html.spec.whatwg.org/multipage/images.html#normalizing-the-source-densities),
[updating image data](https://html.spec.whatwg.org/multipage/images.html#updating-the-image-data)
and [img representation](https://html.spec.whatwg.org/multipage/embedded-content.html#the-img-element).
The bounded integer subset distinguishes [non-negative integer syntax](https://html.spec.whatwg.org/multipage/common-microsyntaxes.html#non-negative-integers)
from the broader [rendering dimension parser](https://html.spec.whatwg.org/multipage/common-microsyntaxes.html#rules-for-parsing-dimension-values).
Full rendering-time recovery remains outside this subset.

See HTML [dimension hints](https://html.spec.whatwg.org/multipage/rendering.html#attributes-for-embedded-content-and-images)
and [image rendering](https://html.spec.whatwg.org/multipage/rendering.html#images-3),
[CSS Cascade 5 §6.5](https://www.w3.org/TR/css-cascade-5/#preshint),
[CSS Sizing 4 §4.1](https://drafts.csswg.org/css-sizing-4/#propdef-aspect-ratio)
and [CSS Images 3 §4](https://www.w3.org/TR/css-images-3/#sizing).
These references identify the intended semantics. Current external
revisions were unavailable for independent verification.
