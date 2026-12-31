# AK7 — Image replaced-element sizing (#1148)

## Ownership

[AK1 §§6–8](ak1-image-media-resource-loading-contract.md) and
[AK6](ak6-image-intrinsic-metadata.md) define the resource and metadata
boundaries. Browser owns selection, addressing, acquisition, decode, worker
admission and retirement. Each accepted document maps materialized HTML img
IDs to typed inputs. A frame borrows the map. A retained box copies numerical
evidence and the separate presentation data. An exact accepted association
permits presentation for ordinary images, posters and established
[AQ7 responsive winners](../rendering/aq7-responsive-images.md). A compatible shared
operation can supply dimensions to several owners with independent draw authority.

The Tab, generation, DOM handle and version must match. Each attached
operation must belong to the current epoch. Validated raster dimensions
survive texture or retention refusal. Detachment, failed association checks,
missing sources and discarded results cannot supply stale natural sizes.
The map uses fallible reservation and indexed lookup. At 4,096 owners and
at most 192 bytes per key and value together, one logical payload is at most
768 KiB. Current and staged maps together use at most 1.5 MiB of logical
payload, excluding hash table overhead. No extra authored strings, URLs or
pixels enter that payload. Existing discovery, acquisition and worker limits
continue to apply.

CSS compares eligible dimensions with [AF6](../css/af6-cascade-ordering-winner-selection-contract.md)
winners before [AF7](../css/af7-specified-value-defaulting-source-resolution.md)
defaulting. The selected picture source supplies both candidates when either
attribute exists there, even if empty or invalid. Otherwise the img pair
applies. Missing, empty, invalid and out-of-range candidates give no length.
AK6 integer syntax accepts zero through u32::MAX. An ordinary author rule,
including explicit auto, overrides a hint. A positive pair also provides an
independent non-inherited auto ratio. Layout receives computed values and
owner evidence. It never parses dimensions, resolves URLs or fetches images.

## Sizing

Natural dimensions are validated width and height divided by selected
density. Natural W:H takes precedence over an authored ratio. Zero density
or an unrepresentable pair can leave only that exact ratio. Both dimensions
must survive the transfer into positive finite geometry. A missing ratio
stays absent even when the default rectangle has a 2:1 shape.

| Definite content axes | Preferred size |
| --- | --- |
| Both | Use each independently, including zero and distortion. |
| Width only | Transfer through the ratio to height, otherwise use natural height or 150px. |
| Height only | Transfer through the ratio to width, otherwise use natural width or 300px. |
| Neither, usable pair | Use the density-corrected fractional dimensions. |
| Neither, ratio only | Contain within 300 × 150. A square yields 150 × 150 and 3:1 yields 300 × 100. |
| Neither, no usable evidence | Use 300 × 150 for unavailable, pending, unsupported or failed images. |

An 80px width alone without a ratio gives 80 × 150. The default supplies
engine geometry only. It never revives a losing hint or implies a raster.
The [X6](../rendering/x6-percentage-sizing-targeted-subset.md) containing
content size supplies percentage bases independently from narrowed available
space. An indefinite preferred percentage acts as auto and retains its
deferred reason. Ignore unresolved individual constraints. Live normal flow
currently lacks a definite height basis.

Apply [X5](../rendering/x5-min-max-sizing-constraints.md) max-width, then
the atomic available-content clamp including zero, then min-width. Minimum
wins conflicts. Transfer a changed final width to an automatic height when
a ratio applies. Definite heights remain fixed. Expand once by padding and
[AA3](../rendering/aa3-border-rendering-box-decoration.md) used borders.
Transparent solid borders count. Absent styles contribute zero. Margins
remain external. Intrinsic measurement uses indefinite bases and includes
edges and positive margins once, following
[X10](../rendering/x10-sizing-invariants-extension-hooks.md).

Inline images wrap atomically with a bottom-edge baseline and line strut.
Automatic image-containing flow measures and replays without a synthetic
bottom clip, including nested inline blocks. A 10 × 1,000,001 image contributes
its final line and moves following siblings. A definite height still limits line
admission for atomic fragments. Text and ordinary inline slices keep their
positions on lines that overflow that height.
Measurement and replay track remaining line width and cumulative height
relative to the content box. A fixed-size accumulator sums finite binary32
advances and strut metrics in units of 2^-149 CSS px. Wrapping rounds the
remaining capacity down to an admissible token width. The final line fit
check uses the local height limit. Fragment coordinates, baselines and
automatic height round independently to nearest, with ties to even.
An ordinary block image participates in [AL1](../rendering/al1-normal-flow-layout-contract.md)
flow as a replaced leaf without the atomic width clamp. Forced axes remain
authoritative. Suppressed boxes, foreign elements and controls keep their
own behavior.

Image geometry uses binary64 products before conversion. Each used component
has an absolute limit of 2^64 CSS px. Only margins can be negative. Clamp
margins and used edges before summation, including a pair of finite 2e38px
margins. Five components bound a border axis and seven bound an advance.
Even 4,096 such advances stay below 2^79. Nonfinite or positively underflowing
transfers use independent-axis fallback. Range flags record loss. Numerical
extent does not drive allocation or loop counts.

## Invalidation

Rejectable DOM and stylesheet staging precedes installation. On acceptance,
install identities, reconcile bindings and compare final owner inputs before
the single [AF4e](../css/af4e-selector-invalidation-parser-conformance-closeout.md)
publication decision. A changed candidate or provenance widens a missing or
suffix plan under [AF9](../css/af9-selector-cascade-invalidation-dependencies.md).
Preserve stronger reasons. Rejected batches contribute no speculative facts.
A failed inventory removes old inputs without rejecting an accepted DOM.
Stylesheet reconciliation retains separate authority and dispatches first.

Selection, density, attachment, availability, presentation and exact alt
changes invalidate replaced metadata and paint. Preserve absent, empty and
distinct nonempty alt values. Worker completion refreshes intrinsic inputs
before [AC6](../rendering/ac6-retained-layout-artifact-foundation.md) reuse,
without recascading authored hints. Retirement clears associations. Compatible
frames may reuse Layout. Image loading never gates AJ9 settlement.

## Validation

[R8](../css/r8-cascade-style-resolution-debug-output.md) records effective
sources. The internal image-sizing v1 view lists decisions in layout order,
including basis, fallback, transfer, constraints, range and content and border
sizes. A 16 KiB budget reserves 1 KiB for the summary, permits 1 KiB scratch
per row and caps output at 64 rows with an omission count. No addresses,
authored strings, alt contents, raw IDs, worker errors or timings are included.
Observation never schedules work.

The AK7 CSS tests cover priority, defaulting, prefix eligibility and reuse.
Layout tests cover numerical boundaries, wrapping, block siblings and retained
replay. Browser worker and frame tests compare materialized and fresh layouts
in package defaults and with conformance observation. These are regression
contracts, without a dedicated cross-engine qualification claim.

## Limitations

References include WHATWG HTML source selection, density normalization,
[dimension hints](https://html.spec.whatwg.org/multipage/rendering.html#attributes-for-embedded-content-and-images)
and [images](https://html.spec.whatwg.org/multipage/rendering.html#images-3),
[CSS Cascade 5 §§6.5 and 7](https://www.w3.org/TR/css-cascade-5/#preshint),
[CSS Sizing 4 §4.1](https://drafts.csswg.org/css-sizing-4/#propdef-aspect-ratio),
[CSS Images 3 §§4.3.1–4.3.2](https://www.w3.org/TR/css-images-3/#default-sizing)
and CSS 2.2 §§9.2.2, 10.3.2, 10.3.4 and 10.4–10.7.

The integer parser, available-space clamp, finite limits and unavailable
rectangle are engine subsets. Full broken-image and alt rendering, general
aspect-ratio syntax, min-height and max-height, comprehensive percentage
height propagation, advanced flex and positioned sizing remain open.
AK8 owns drawing and placement including object-fit and object-position.
AK9 owns media and AK10 dedicated fixtures and milestone closeout.
Responsive expansion, CSS image loading, additional decoders, playback
and GPU work remain outside this contract.
