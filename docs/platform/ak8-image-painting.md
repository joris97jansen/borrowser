# AK8 — Painting static HTML images (#1149)

## From a selected attachment to a draw

Browser supplies a read-only provider for the current frame. The accepted
inventory binds a document-local owner to a selection and operation. Only
a winning HTML `img[src]` can present. Layout obtains the resolved source
through Browser's exact authored-source check. At drawing time Browser
checks the current binding, owner, operation, generation, epoch, complete
resource key, attachment, visibility and validated ready presentation.
A responsive-only owner can share an acquisition and natural dimensions
without acquiring permission to draw. Missing or inconsistent associations
cannot select another owner's resource.

Managed texture IDs are local to the egui texture manager that installed
the image. Browser checks that manager on every pass, including retained
replay. A context clone sharing the manager can draw the image. A different
manager gets the failed placeholder and a `Failed(ManagerMismatch)` outcome
for visible content, even if it has allocated the same numeric ID. Intrinsic
dimensions and the original texture remain available. Returning to the
installing manager needs no new fetch, decode or upload. Manager identity
stays out of retained Paint and snapshots.

Browser owns scheduling, decoding, texture installation and retirement.
Paint borrows the current provider for immediate execution. It never loads,
selects, resolves URLs or decodes. The [AK5 decoder](ak5-image-decoding.md)
and [AK6 evidence](ak6-image-intrinsic-metadata.md) govern availability.
A successfully recovered JPEG and a valid admitted image body on an HTTP
404 or 500 response can both draw. Checked dimensions may survive refusal
of a texture, conversion allocation or retained pixel storage.

## Geometry and current CSS subset

[AK7](ak7-image-replaced-element-sizing.md) supplies used sizes. A wrapped
inline image uses the final border fragment, including the margin offset
already applied during line layout. An ordinary block image or a direct
flex item uses its final box. Layout adds used border and padding insets
and supplies the original content axes independently of border rounding.
The border rectangle remains available in document coordinates to input.
Paint accumulates the difference between each inline block's final fragment
and its prelayout anchor through nested placements. Layout combines that
translation, the local anchor, used spans and viewport origin before
rounding each image corner. Ancestor overflow clips use the same mapping.
This keeps small local offsets and visible extents when scrolling cancels
a large wrapped line position, document position or padding. Paint supplies
the signed outline offset when projecting the outer corners. Structural
AA8 operations use the same projection with a zero viewport origin.

Both immediate drawing and AA8 start right and bottom borders at the far
content edges plus trailing padding. The background ends and the
outline starts at the outer border edges derived from the same
content geometry. Paint uses Layout's projected edges to end the
perpendicular border and outline strips. This preserves the
[CSS Box 3 §2.1](https://www.w3.org/TR/css-box-3/#box-edges) border
around the padding even when the total rounds away the content.

Paint maps the full raster to the content box with linear filtering and
white tint. It can enlarge, shrink and stretch independently on either
axis. The natural ratio survives when the used geometry preserves it.
The supported default follows
[CSS Images 3 §4.5, 18 December 2023](https://www.w3.org/TR/2023/CRD-css-images-3-20231218/#the-object-fit).
Initial fill leaves no spare positioning space under
[§4.6](https://www.w3.org/TR/2023/CRD-css-images-3-20231218/#the-object-position).
Authored `object-fit` and `object-position` are unsupported. Their
declarations leave this mapping unchanged.

The destination stays fixed under a partial clip. When Layout supplies
an overflow clip for an image, Paint uses the projected border corners
for that clip. Intersection with the content box, ancestor overflow,
viewport and repaint clips keeps the independent endpoints through
backend conversion and preserves the normalized UV range. Empty or
invalid destinations and fully clipped images produce no raster or
placeholder shapes. Background and border precede content. The element's
outline remains outside its own content clip and inside ancestor clips.

## Order and reuse

[AA7](../rendering/aa7-deterministic-paint-ordering-layering-rules.md)
and [AB4](../rendering/ab4-stacking-context-paint-order.md) govern ordering.
An enclosing inline container owns its flattened text and underline.
Atomic controls, inline blocks and images have their own generated boxes.
Resolve ownership and translated anchors before negative contexts execute.
Each placed atomic is visited once, at its fragment or its own child
context slot. Omitted atomic fragments cannot reappear during recursion.
Inline blocks translate their descendants and overflow clips together.
Only completed block flow placement or both flex axes authorize a box
anchor. In [W7](../rendering/w7-inline-formatting-context-foundations.md)
mixed inline blocks, pre-sized atomics without a line fragment and their
descendant contexts stay omitted. The trace counts their unplaced images.

This applies the current subset of
[CSS 2.2 §9.9.1](https://www.w3.org/TR/CSS22/visuren.html#z-index) and
[Appendix E.2](https://www.w3.org/TR/CSS22/zindex.html#painting-order).
AA5 keeps its adjacent text-then-underline order. Full CSS painting order,
inline decoration expansion and advanced positioned sizing remain open.

[AC7](../rendering/ac7-retained-paint-artifact-reuse-repaint-planning.md)
retains semantic facts only. A reused frame binds the current layout and
resource provider again. The transient sequence, texture identifiers,
pixels and draw evidence do not enter the retained Paint artifact.
A failed sequence preparation yields an incomplete frame on fresh and
reused passes. Browser preserves pending work and withholds the draft.
Recorder failure alone leaves drawing and acceptance unchanged.

## Deterministic fallback

| State | Visible result when space permits |
|---|---|
| Missing, unissued or suppressed | Placeholder with alt, or IMG if absent |
| Loading or decoding | Loading status and optional alt |
| Acquisition failure, unsupported format, rejected decode, worker failure or presentation refusal | Failed status, broken marker and alt, or Broken image if absent |

Empty alt remains empty. All placeholder visuals share the content clip.
Preview at most 1,024 UTF-8 bytes at a character boundary and display at
most 32 alternative-text lines, with ellipsis where it fits. Tiny boxes
can omit text or marker details. Before measuring status or alternative
text, bound the logical size to 1,024 points and require four rounded-up
physical ems plus two pixels to fit the live font atlas width. This
conservative budget accounts for scale and the bundled fallback fonts.
Unsafe sizes omit that text while retaining clipped placeholder geometry. This is a limited fallback under
[HTML §4.8.3](https://html.spec.whatwg.org/multipage/embedded-content.html#the-img-element)
and [§15.4.2](https://html.spec.whatwg.org/multipage/rendering.html#images-3).
Full contextual broken-image rendering remains deferred.

## Evidence and bounds

[AA8](../rendering/aa8-paint-debug-visual-regression-surface.md) exposes
resource-independent structural ordering. With Browser's
`conformance-observation` feature, `CompletedPageFrame::image_paint_snapshot`
reports the accepted immediate pass. It shares the existing current-frame,
settlement and discard checks. AJ9 can settle while images remain pending.
Reading the evidence performs no work on the resource queue.

Rows follow image execution order, with a zero-based attachment ordinal
where available, placement, outcome, alt presence, ready dimensions,
destination and effective clip. Coordinates are logical viewport points
in left, top, right, bottom order. A dash denotes unavailable geometry.
The snapshot excludes authored text, URLs, credentials, pixels, resource
identifiers, backend handles and timing. It retains up to 64 rows, limits
formatting scratch to 1 KiB and reserves 1 KiB of the 16 KiB output limit
for summary information. The summary distinguishes omitted rows, images
without a placed fragment, and unavailable recording. Serialization allocation failure returns no snapshot.

Regression fixtures in
[GFX](../../crates/gfx/src/paint/images/tests.rs) and
[Browser](../../crates/browser/src/tab/tests/image_fetch/paint.rs)
compare structural output, actual clipped shapes, uploads and retained
replay. This evidence does not establish GPU rasterization or general
cross-engine parity. Additional codecs, responsive presentation, posters,
CSS image painting, playback, caching and compositor work remain outside
AK8.
