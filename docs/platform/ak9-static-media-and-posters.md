# AK9 — Static HTML media and posters (#1150)

## Discovery and purpose

Browser extends the [AK1 resource contract](ak1-image-media-resource-loading-contract.md)
at accepted DOM publication. Ordinary HTML children are visited in preorder.
Each video or audio produces a record, even without a source. Each immediate
HTML source or track child points to its parent's occurrence. Only unqualified
attributes participate. Template contents, foreign lookalikes and unrelated
source or track nodes are excluded. HTML descendants at integration points
remain eligible. The AH7 inventory, picture selection, AK2 totals and AK3 jobs
keep their existing meanings. Descendant images remain discoverable even
when their boxes are suppressed.

Media src presence, including an empty value, shadows child alternatives.
Without it, alternatives keep their authored order. A track is independent.
AH resolves nonempty references against the committed active base with
Media purpose. Missing, empty, whitespace, failed parsing and retrieval
capability are separate facts. Source type uses the existing HTTP-token
essence check. Invalid syntax, deferred parameters and unsupported bare
types are distinguished. All media formats are unsupported for playback.
Media conditions are unevaluated. No media or track reference can issue a
request, start decoding or select a playable winner, even for an image URL.

A video's absent or literally empty poster has no winner. Every other token
goes unchanged to AH with Image purpose. Whitespace can resolve to the base
path and query. The legacy direct-image whitespace exception stays specific
to img. The complete URL, including fragment, and the transport target have
separate roles. Poster selection has density 1 and no responsive ordinal.

## Lifetime and failure

Video owners join the [AK4 two-pass attachment order](ak4-image-fetch-results.md)
with ordinary images. The accepted owner and source role, element, token,
density and document epoch control reuse. Unchanged associations keep their
frozen base and outcome through later base changes. Current discovery can
differ. A new token uses the current base. Replacement, removal, clear and
navigation withdraw old entitlements. Earlier queued survivors keep their
positions. Draining old work can release credit without publishing stale data.

Only eligible posters enter AI Image GET. A file: poster requires a file:
document before operation lookup, sharing or issuance. A file base or an
existing legacy image operation cannot grant this access. Legacy img policy
is unchanged. Unsupported capabilities, including deferred data/blob and
reserved WebSocket routes, remain unissued. Existing HTTP credential,
origin and redirect checks apply. Compatible owners can share an operation.
A responsive sibling can share dimensions without acquiring draw permission.

The [AK5 decoder](ak5-image-decoding.md) accepts sealed usable representations
under its existing PNG and restricted JPEG profiles. HTTP error status alone
does not discard a valid image. Empty and partial bodies, transport failures,
XML, unsupported formats, corrupt images, worker failures and presentation
refusals retain their individual outcomes. A poster failure leaves siblings
independent. AJ9 static input settlement does not wait for poster completion.

## Sizing and rendering

The [AK7 sizing contract](ak7-image-replaced-element-sizing.md) applies to
video's own supported integer width and height hints. CSS retains author
precedence, including explicit auto. A positive pair can supply a ratio.
Validated natural raster dimensions take priority for ratio transfer and can
survive texture refusal. With no usable ratio, defaults are independent
300 × 150 CSS pixels. A definite width of 80 alone yields 80 × 150, or 80 × 40
with a natural 2:1 raster, before constraints. Default axes supply no natural
ratio. Child source dimensions do not size the video.

Layout treats video as an image-backed leaf for inline, inline-block and
normal-flow block geometry, with the existing direct flex item subset.
Display none suppresses it. No-UI HTML audio computes to display none even
under important overrides. Neither audio nor video generates fallback
descendant content, anonymous runs, positioned descendants or child hit
targets. An enclosing link retains its action. The DOM remains intact.

[AK8 drawing](ak8-image-painting.md) extends presentation to authorized
posters. Browser checks the role, owner, complete source, operation, epoch,
generation and current texture manager on fresh and retained passes. GFX
centers the largest contained raster in the used content box. A 2:1 image
in 100 × 100 draws at 100 × 50 with 25px above and below. Clip the result
without changing UVs or rescaling. Pending, absent, failed and refused content
and uncovered areas are transparent. Decoration remains. Ordinary images
retain fill and placeholder behavior. Publication invalidates changed hints
and associations. Late resource changes refresh metadata and drawing without
recascading unchanged hints.

## Bounds and evidence

- Shared traversal admits 65,537 nodes, depth 1,024 and 262,144 examined
  attributes. Media adds at most 4,096 owners and 8,192 records. Ordinary
  image discovery spends first, then posters, then deferred references.
  Relevant values have 16 KiB individual and 10 MiB aggregate limits.
  AH charges each token plus repeated base up to 64 KiB and 10 MiB total,
  results up to 192 KiB and 16 MiB total, and 65,536 diagnostics.
- An incomplete media inventory cannot install a prefix. Deferred resolution
  exhaustion removes deferred outcomes while keeping admitted posters.
  Combined attachment count overflow refuses video attachments while retaining
  ordinary images. An unverifiable shared publication discards associations.
- AK4 limits remain shared across 4,096 attachments, 128 operations and four
  transfers including drains. URL and context bounds are 8 and 16 KiB.
  Attachment storage and staging work remain 16 and 64 MiB. Operation metadata
  is bounded at 256 KiB, delivered bytes at 20 MiB per image and acquisition
  at 96 MiB. AK5 retains one decoder, 8,192 per axis, 16,777,216 pixels,
  64 MiB RGBA, 288 MiB modeled worker memory and 128 MiB retained pixels.
- Tab's internal `media_resource_debug_snapshot` pairs current discovery and
  frozen attachment outcomes. Follow the attachment ordinal into fetch,
  decode, intrinsic and accepted paint evidence. Reads do not pump work.
  Output is limited to 16 KiB with 64 records, 32 diagnostics, 1 KiB scratch
  and a reserved 1 KiB footer reporting omissions and refusal. No private URLs,
  authored strings, headers, bodies, handles, timings or backend messages.
- Browser's image_fetch media, layout and paint regressions cover request
  absence, policy, lifetime and replay. The observation-enabled file-worker
  smoke checks terminal decoding, a failed sibling and actual mesh output.
  CSS, Layout and GFX tests cover reuse, suppression, hit testing and clipping.

## Standards and limitations

The approved subset follows the WHATWG Living Standards consulted 2026-12-21.
[Poster determination](https://html.spec.whatwg.org/multipage/media.html#attr-video-poster)
uses destination “image”. The [URL basic parser](https://url.spec.whatwg.org/#concept-basic-url-parser)
handles leading and trailing “C0 control or space” before the
[relative state](https://url.spec.whatwg.org/#relative-state).
[Resource selection](https://html.spec.whatwg.org/multipage/media.html#loading-the-media-resource)
explains direct src precedence over [source](https://html.spec.whatwg.org/multipage/embedded-content.html#the-source-element).
A [track](https://html.spec.whatwg.org/multipage/media.html#the-track-element)
has no independent rendering. [Video representation](https://html.spec.whatwg.org/multipage/media.html#the-video-element)
describes “transparent black with no natural dimensions”.
[Replaced elements](https://html.spec.whatwg.org/multipage/rendering.html#replaced-elements)
specifies centered containment and no-UI audio suppression “irrespective of CSS rules”.
[Dimension hints](https://html.spec.whatwg.org/multipage/rendering.html#attributes-for-embedded-content-and-images),
[CSS Sizing 4 §4.1](https://www.w3.org/TR/css-sizing-4/#propdef-aspect-ratio)
and [CSS Images 3 §4.5](https://www.w3.org/TR/css-images-3/#the-object-fit)
inform ratio and placement within AK7's existing limits.

[HTML controls](https://html.spec.whatwg.org/multipage/media.html#attr-media-controls)
normally recommends UI when controls are present or scripting is disabled.
This static subset exposes no UI in either case. Playback, controls, streaming,
timed cues, media events, JavaScript media APIs, autoplay and preload behavior,
general authored object-fit and object-position, scheduling and cache redesign
remain outside AK9. AK10 retains dedicated comparison fixtures and closeout.
