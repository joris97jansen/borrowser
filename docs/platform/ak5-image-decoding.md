# AK5 static image decoding (#1146)

[AK1](ak1-image-media-resource-loading-contract.md) assigns decoding to
Browser. [AK4](ak4-image-fetch-results.md) owns acquisition. The
[resource manager](../../crates/browser/src/resources.rs) admits only a
complete sealed representation with selected response metadata. Acquisition
and presentation settle independently. HTTP 404 and 500 can carry valid
images. A failed prefix, empty body, null body, partial 206, cancelled fetch
or conflicting terminal cannot become a decode job.

The private [decoder](../../crates/browser/src/resources/decoder.rs) borrows
immutable bytes and a declaration category from the selected response.
Its outcome preserves selection alongside either checked pixel dimensions
and tightly packed, row-major, straight RGBA8 or a typed failure. The UI
performs the one conversion to egui's premultiplied representation. Grayscale
replicates into RGB, absent alpha becomes 255 and 16-bit samples round to
the nearest 8-bit value. These are stored raster dimensions. No EXIF
orientation, ICC conversion, density correction or aspect-ratio inference
is applied here. AK6 owns natural metadata. Layout and Paint keep their
existing ready-image and placeholder interfaces.

## Identification and profile

The relevant standards are the HTML [image processing model](https://html.spec.whatwg.org/multipage/images.html#images-processing-model)
and [updating image data](https://html.spec.whatwg.org/multipage/images.html#updating-the-image-data),
Fetch [MIME extraction](https://fetch.spec.whatwg.org/#concept-header-extract-mime-type)
and MIME Sniffing [§8.2](https://mimesniff.spec.whatwg.org/#sniffing-in-an-image-context)
and [§6.1](https://mimesniff.spec.whatwg.org/#image-type-pattern-matching-algorithm).
Browser implements a restricted image-context policy. Authored source type
hints are a separate selection decision.

* Empty decoder input is an error. AK4 already rejects empty bodies.
* Preserve XML precedence for application/xml, text/xml and any subtype
  ending in +xml, including SVG. Even a raster signature cannot override it.
* Otherwise the eight-byte PNG signature or FF D8 FF JPEG signature wins.
  Record disagreement with a parsed declaration. Missing, empty and unusable
  declarations remain distinct and permit byte selection.
* Recognized GIF, WebP, BMP, TIFF and icon/cursor signatures are unsupported.
  Without a recognized signature a PNG or JPEG declaration produces a bad
  signature error. Other input is unsupported. No URL guessing, retry with
  another codec, request issuance or execution of embedded content occurs.

The [workspace](../../Cargo.toml) and [lockfile](../../Cargo.lock) supply
image 0.25.8, png 0.18.0, zune-jpeg 0.4.21 and zune-core 0.4.12.
The allowlist is independent of incidental feature unification. GIF still
frames, SVG rasterization, WebP, other formats and animation are deferred.

### PNG

The [structural reader](../../crates/browser/src/resources/decoder/envelope.rs)
checks the full stream, following [PNG](https://www.w3.org/TR/png-3/)
§§5.4, 5.6 and 11.2. It checks lengths, type syntax, CRC field extents,
a single legal first IHDR, palette presence, ordering and size by color
type, one contiguous IDAT run with positive total payload and a zero-length
terminal IEND with its fixed CRC. Unknown critical chunks fail on either
side of IDAT. Chunk data is opaque to marker recognition. APNG controls
acTL, fcTL and fdAT reject the representation even when its default
image is separate from the animation.

The PNG reader expands palette, transparency and sub-byte samples. Both
interlace methods and legal grayscale, grayscale-alpha, RGB, indexed and
RGBA depths are admitted. Decode must produce a complete frame of the
expected size. In image's codecs/png.rs, read_image uses next_frame.
png's decoder/mod.rs and decoder/stream.rs can finish image data before
parsing later chunks. Browser checks through IEND independently. This
does not validate all ancillary semantics, every checksum or every unused
compressed byte.

### JPEG

The profile follows [T.81](https://www.w3.org/Graphics/JPEG/itu-t81.pdf)
Annex B, especially B.2.2–B.2.4, and Annexes F and G. Require SOI, one
8-bit Huffman SOF0 or SOF2, nonempty scans and final EOI. Grayscale uses
one 1×1 component. YCbCr uses ordered IDs 1, 2, 3 with 1×1 chroma and
1×1, 2×1, 1×2 or 2×2 luma. Only one pre-frame Adobe APP14 with transform
1 is allowed for color. APP0 must have at least five payload bytes.
AVI1 implicit MJPEG tables are excluded. Frame, transform, quantization,
restart and application metadata cannot change between scans.

Validate segment extents, nonzero 8-bit quantizers, complete canonical
Huffman tables and symbols, current table destinations, scan identities,
byte stuffing and ordered restart markers under a nonzero restart interval.
Each entropy span must contain data. Baseline requires exactly one scan of
all components, coefficients 0–63 and no approximation. zune-jpeg's
mcu.rs checks tables once before its inner unchecked lookups. A second
sequential scan could change selectors after that check.

Progressive starts with initial DC for all components. Subsequent AC scans
cover one initialized component and a band within 1–63. Track the last
approximation for each coefficient. An initial transmission cannot overlap
a previous one. Refinement must start from the previous low bit and move
one bit lower. Both positions are bounded by 13. Check unused selectors
and revalidate every required table after any DHT update, including the DC
lookup during refinement in mcu_prog.rs. Not all AC bands or low bits need
be transmitted. Missing structure, absent tables, invalid sequencing and
codec failures are recoverable. The image JPEG wrapper disables strict
mode. zune-jpeg's bitstream.rs can pad damaged entropy. We do not verify
every MCU, restart distance or entropy code independently. A recovered
frame can therefore succeed despite entropy damage.

## Per-manager resource accounting

AK4 keeps its four transport slots, 128 operations, 20 MiB encoded limit
and 96 MiB acquisition pool. Shared sealed capacity remains charged once
through matching lease return. The following limits apply separately.

| Quantity | Bound |
|---|---|
| Width and height | Each 1–8192, product at most 16,777,216 |
| Structure | 4,096 PNG chunks or non-restart JPEG markers, 2 MiB non-image payload, one PNG ICC profile |
| JPEG work | 32 scans, 1,048,576 restart markers, at most 32 times the padded block ceiling across scans |
| Native buffer | 128 MiB PNG or 48 MiB JPEG |
| Final pixels | Exactly width × height × 4 bytes, at most 64 MiB |
| Worker | One outstanding slot with a 288 MiB modeled payload ceiling |
| UI conversion | At most 64 MiB RGBA plus 64 MiB Color32 |
| Retained | 128 MiB logical pixel bytes across distinct ready textures, including hidden ones |

Before native decoding, check dimensions, arithmetic, structural work and
the modeled peak. Check reported dimensions, channel representation and
exact total bytes before allocating the native destination. Browser uses
fallible exact reservations and checks capacity. RGBA8 reuses native
storage. Other representations need one conversion destination. At
consumption recheck dimensions, exact length, entitlement, current egui
texture-side limit and remaining retention before constructing a texture.

The following estimates are specific to the locked implementations and
must be revisited on codec changes.

* PNG charges 128 + 64 + 32 = 224 MiB. PngDecoder::with_limits installs
  an 8 MiB codec budget before reading metadata. In png's decoder/stream.rs
  raw chunk growth and retained metadata debit that budget. The encoded
  ancillary payload is at most 2 MiB. A single iCCP uses fdeflate 0.3.7
  decompress_to_vec_bounded with the remaining budget. Allow up to 16 MiB
  for its geometrically grown output capacity, 8 MiB for other charged
  payload and 8 MiB for row storage, metadata expansion and fixed scratch.
  In decoder/unfiltering_buffer.rs the initial capacity is at most 128 KiB.
  A filtered row is at most 65,537 bytes. The shift threshold is at most
  four such rows rounded to 64 bytes, plus previous/current rows and the
  32 KiB lookback in decoder/zlib.rs. Growth uses 8 KiB increments and
  final inflater flushing uses 32 KiB increments. Completed rows are
  consumed incrementally. read_decoder.rs discards remaining image data
  after the frame. The inflater's main tables have 4,096 and 512 u32
  entries. No animation canvas is constructed.
* JPEG charges at most 48 + 64 + 20 + 112 + 16 = 260 MiB. The image
  codecs/jpeg/decoder.rs constructor copies the encoded slice. With maximum
  sampling factors H and V, charge ceil(width/(8H)) × ceil(height/(8V))
  × sum of component sampling products padded blocks, each with 64 i16
  coefficients. Reject over 112 MiB before invoking the codec. The full
  block arrays in mcu_prog.rs coexist with row processing. The admitted
  baseline path in mcu.rs needs no second full coefficient plane.
  In components.rs and misc.rs each stride is at most 8,192 samples,
  vertical sampling at most two, upsample ratio at most four and the
  extra upsample multiplier at most two. Even charging each of three
  components for 16 raw, four neighbor, eight first-row and 64 upsample
  rows of i16 per stride costs under 5 MiB. The 16 MiB allowance also
  covers row scratch, bounded APP copies, component records, quantizers
  and at most four DC and four AC table slots.

These are logical payload and admission bounds. The image allocation
limit is best effort. Allocator overhead, process RSS, external library
overhead, GPU residency, other tabs, system OOM and wall-clock completion
are outside this contract. The production release profile aborts on panic.
Recovery uses validated inputs and typed results without unwind handling.

## Scheduling, recovery and observation

A lazy [serial worker](../../crates/browser/src/resources/decode_worker.rs)
has capacity-one job and completion channels. The lease spans submission,
execution and unconsumed completion. Waiters remain in the bounded entry
inventory. Tab dispatch takes the current repaint handle at admission,
including when a frame pumps a previous result. Replacing the handle
leaves launched jobs unchanged. Direct manager callers supply their own
handle at acquisition completion and keep automatic admission on pump.

A worker drops its input reference and queues the outcome before requesting
repaint. If it exits with an unpublished job, it releases the input and
disconnects the result channel before requesting a recovery frame. That
frame returns the matching lease, reports worker loss for a current attempt
and lets a waiting sibling start on a replacement worker. Process aborts
cannot deliver this notification. Closing a manager disconnects the
channels without a UI-thread join.

For a fixed set of eligible owners, costs and capacity, choose the earliest
acquired waiter by monotonic operation ID. Bypass earlier unresolved
contenders only if 64 MiB for each and the candidate all fit. Otherwise
wait for earlier settlement. Charge actual successful costs. A result too
large for the remaining capacity fails terminally. Newly entitled responsive
resources change the contender set and cannot evict ready siblings.

Ordinary img src, established [AQ7 responsive winners](../rendering/aq7-responsive-images.md)
and eligible posters can independently grant presentation. Sharing, rejoining before
consumption, stale identity checks, private hidden textures and cancellation
follow AK4. Discard a valid invisible result without invalidation. Permit
one restart from the sealed bytes, then exhaust the attempt budget on a
second discard. Genuine failures remain terminal. Matching retired returns
release credit without installing pixels. No refetch or fallback follows.
AJ9 assembly and retained-frame acceptance stay independent.

The internal image_decode_debug_snapshot observes binding order, sharing,
selection, mismatch, attempt and disposition without pumping or scheduling.
It uses 64 rows, 1 KiB row scratch, a reserved omission footer and 16 KiB
total. It omits private inputs, raw errors, handles, times and addresses.
Failure status uses controlled messages.

[Decoder tests](../../crates/browser/src/resources/decoder/tests.rs) and
[Browser tests](../../crates/browser/src/tab/tests/image_fetch.rs) exercise
pixels, bounds and lifecycle. The [supervised release probe](../../crates/browser/examples/ai5_abort_probe.rs)
requires actual optimized execution. A successful type-check alone provides
no production abort evidence. Dedicated AK fixtures remain with AK10.
