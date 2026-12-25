# AK4 image fetch results (#1145)

Browser retains a typed acquisition outcome for a selected HTML image. Acquisition
ends at a complete eligible representation. Bytes may still be corrupt, unsupported
by a decoder or unrelated to any image format. See [AK1 ownership and failure
rules](ak1-image-media-resource-loading-contract.md) and [AK3 static
selection](ak3-static-image-candidate-selection.md).

## Publication and ownership

Browser consumes committed selections and jobs in owner order at DOM publication
and on [AQ7 environment transitions](../rendering/aq7-responsive-images.md).
Selection and snapshot queries remain passive. A responsive winner suppresses
the fallback even on failure. Established responsive winners can present.
Whitespace-only `src` stays unissued for compatibility. A nonempty reference to
the document is eligible.

Each owner keeps its source kind and element, occurrence and candidate ordinal,
density, token, acceptance identity, frozen base and address or failure. Current
order can change. An unchanged association across a move, base edit or fragment
traversal retains its original resolution. A passive selection can reflect a
newer base. A density-only environment transition for the same authored winner
can preserve the exact frozen request. Changed authored selections and new
owners use current inputs. Replacement,
clear and removal revoke entitlement. Rejected publications do not replace the
inventory. If an accepted publication cannot be reconciled, Browser exposes
unavailable inventory and retires the unverifiable bindings. It removes queued
jobs and their keys so a corrected publication can admit them again in the
same generation. Issued keys stay retired and outstanding transfers keep
their drain slots until terminal delivery.

At acceptance Browser constructs an AI GET from the complete Image address,
document URL including fragment and retained origin. The immutable request
includes the generation, headers and redirect policy. A queued job keeps this
request through fragment navigation. Dispatch requires current epoch, generation,
owner and origin entitlement and sends the checked Image route without a
stylesheet slot. The original complete URL is the bus key. Transport targeting
can omit its fragment. Tab, generation, route, slot and original URL all matter.

Within a document epoch, compatible initial requests share one operation,
including across densities. Opaque origins compare by identity. A new owner
with a different initiator cannot join an occupied key or see its presentation.
The bus lacks an independent attempt identifier. Browser issues at most once
per complete URL per generation, retaining retired keys to suppress ambiguous
retries. An unstarted issued transfer can regain a compatible owner before
its next event. Otherwise unowned delivery drains, queued work is removed
and results lose their last owner. A new navigation generation gets fresh keys.

AH failures, deferred data and blob URLs, reserved ws and wss, unsupported
schemes, AI admission errors including HTTP credentials, missing senders and
disconnected delivery remain distinguishable. A capability or admission
rejection retains the initiating URL and origin within the operation budget.
Equivalent owners of the same key keep their own bindings to that error even
when the first owner leaves. No speculative retry follows.
A responsive file winner requires a file document before sharing or issuance,
irrespective of base. Direct `img[src]` retains the existing AI2 local-file
behavior, including its limited authorization model. File conversion can fail.
No CORS or filesystem authorization guarantee is added.

## Response and failure evidence

Start admits one matching Image response. Retain the immutable original and
reported URLs, parsed provenance, status, ordered fields, content facts and
redirect history. A contextual failure response remains separate from an
admitted selected response. A body chunk requires Start. Completion requires
identical response facts, Image progress equal to accumulated bytes and a
nonempty complete body. A successful result owns the sealed delivered bytes.
Errors retain the typed cause, observed count and coherent supplied context
and progress. Absent evidence stays absent. Conflicting or over-budget evidence
has an omission reason. No failed prefix is exposed as input.

| Evidence | Browser outcome |
| --- | --- |
| Complete applicable HTTP body including 404 or 500 | Acquired with exact status. HTTP error status remains independently observable. |
| Informational final | AI rejects admission. |
| 204, 205, unmerged 304 or partial 206 | Reject the representation, preserve applicable transport evidence and never decode a prefix. |
| Other selected 3xx | Apply normal representation checks after AI selection. |
| Direct file | Require file provenance and completeness, with no HTTP status. |
| Empty, inconsistent, unusable provenance or premature completion | Local failure. |
| Network, coding, limit or cancellation terminal | Preserve typed evidence and release partial capacity. Cancellation suppresses presentation. |

AI alone follows 301, 302, 303, 307 and 308 using AH and the current response
URL. Preserve fragment inheritance and explicitly empty fragments. Missing
Location selects the response. Empty Location resolves normally. Duplicate
Location fields, even identical ones, cause `RepeatedLocation` under the
[AI6 compatibility policy](ai6-redirect-handling-limits-final-url.md).
A repeated target can succeed. Cycles use the ordinary twenty entered follows.
A further follow fails before acquisition 22. Invalid targets, credentials and
forbidden schemes including HTTP redirects to file are rejected. Only entered
transitions count. An entered target can fail with its predecessor as context.
Cancellation before entry adds no hop. Neither a hop nor context proves receipt
of a final response. Intermediate bodies are never image input.

[AI8 response metadata](ai8-response-metadata-and-loader-handoff.md) preserves
missing, empty, unusable and parsed Content-Type evidence. PNG and JPEG
declarations are recognized hints. Other parsed essences are unsupported
declarations. All are advisory so an otherwise complete eligible representation
survives missing or misleading metadata. No default, sniffing or validation is
inferred. Authored source type gates remain a separate selection decision.

## Resource accounting

The inclusive AI limits are 40 MiB of encoded HTTP body and 20 MiB of delivered
Image body after applicable HTTP content decoding. Content-Length is separate
metadata. Image reads coalesce into 32 KiB callbacks, with an accepted tail on
EOF, interruption or failure. Up to 640 chunks per operation imply at most
80 MiB of queued payload and 20 MiB of chunk URL characters across four slots.
HTML and CSS retain their existing granularity.

Browser applies the following per-tab limits.

* At most 4,096 current owner rows and 128 operation entries per generation
  including queued work, retained results and tombstones. First identify every
  surviving queued key across the publication, including those kept by a new
  compatible owner. Only never-issued jobs with no surviving owner free slots.
  Admit replacements in owner order after reserving the survivors' original
  FIFO positions. Install the complete result before dispatch.
* Complete issued URLs up to 8 KiB and document and base serializations up to
  16 KiB each. Variable attachment payload is capped at 16 MiB per inventory,
  with old and staged inventories coexisting. AQ7 adds one bounded copy of the
  owner's original hints and two proof flags per row. The additional fixed fields
  use at most 264 KiB per inventory before struct padding and allocator overhead.
  The 64 MiB publication work allowance covers
  the base copy, token comparison, attachment copies and presentation map
  comparisons. Before each URL index probe, charge for hashing and possible
  comparisons against its resident keys. The first pass also charges the request
  and command copy budget and dispatch origin validation. This conservative charge
  also applies on shared hits and bounds comparison of frozen request fields.
  Reserve for rehashing and insertion comparisons before installation. Exhausting either
  budget rejects the whole inventory before any staged command can escape.
* Up to 256 KiB logical operation metadata per entry, 32 MiB for 128 entries.
  Charge key, request, origin allowance and command copy before issue. Include
  response URL diagnostics, fields, MIME facts and hops before retention.
* Four outstanding transport slots including old drains with their bounded keys.
  Process the FIFO in first-owner order and return scheduling credits in issue
  order. Command failure consumes no slot. A sent command holds its slot through
  the first matching terminal. Cancellation is cooperative. There is no global
  timeout or recovery guarantee for lost events.
* Reserve 20 MiB per dispatch from a 96 MiB acquisition capacity pool. Grow
  lazily with checked arithmetic and fallible reservation. Keep actual retained
  capacity charged once through the last decoder lease. Wait for releasable
  credits or fail locally when retained results prevent another reservation.
  Drop partial storage on failure, cancellation, retirement or replacement.

These limits concern acquisition ownership and queued Image payloads. Allocator
overhead, process RSS, backend header allocations, decoded pixels and GPU
resources are outside these bounds.

## Presentation, recovery and observation

An early responsive acquisition without an established environment can retain
bytes. An ordinary image, eligible poster or established responsive winner can
authorize decode and presentation for a compatible acquisition. One active
attempt per acquisition includes its unconsumed completion. The UI checks operation,
generation, attempt and current entitlement. Rejoining before consumption shares
the attempt. Valid pixels arriving without presentation entitlement are discarded
without installation or invalidation. One restart from the same sealed bytes is
allowed after that discard. A second discard exhausts the budget. A genuine
decode, dimension or worker failure is terminal for presentation. Ready textures
remain private while the operation has no presenting owner. No presentation
outcome changes acquired bytes or triggers a refetch.

The shell supplies the platform repaint handle to existing and future tabs.
Each decoder captures its handle at launch and queues its result before
requesting a frame. The active tab consumes completions and retries queued
acquisitions even when a retired attempt only releases capacity. That release
cannot install pixels or invalidate the page. Inactive tabs resume on activation.

An individual failure leaves siblings and [AJ9 static assembly](aj9-static-page-assembly.md)
independent. Document and stylesheet settlement with an accepted retained frame
can coexist with pending or failed images. Pending navigation preserves the
active document until activation. Parser failure preserves a committed preview,
its frozen bindings and settled evidence. Unfinished work becomes
`DocumentAborted` before document cancellation. While the document is active,
terminal events can supplement a rejected partial, null-body or unusable
response with transport progress or failure evidence. After an allocation or
metadata limit failure, the first matching terminal preserves the local failure,
observed count and omission reason. Browser records the transport cause
separately and checks Image progress against the observed bytes plus any later
discarded chunks. When Start exceeded the metadata budget, Browser can check
the issued identity and budget rejection but cannot compare omitted fields.
No discarded bytes or over-budget response are retained. Parser failure freezes
those facts too. Each remaining flight can only release its own transport credit
once. The preview retains failed document settlement.
Replacement and close revoke ownership. Stale completions cannot invalidate a
different page.

The internal fetch snapshot orders owners by document order with local sharing
ordinals, selected source facts, phase, status, hops, declaration, counts,
transport category and omissions. `hops=None` means history is unavailable.
`hops=Some(0)` means a retained response has an empty redirect chain.
Limits are 16 KiB overall, 64 rows, 1 KiB
scratch per row and 1 KiB reserved for the footer. URLs, authored text,
credentials, raw fields, bodies, backend diagnostics and transient handles are
excluded. Reading the snapshot performs no loading or UI work.

AK5 owns decoder policy. No new formats, intrinsic sizing, responsive display,
CSS or poster loading, image cache, scheduling features, Layout or Paint changes
or dedicated AK conformance are implied.

## Standards references and limits

The supported subset follows the [HTML image processing model](https://html.spec.whatwg.org/multipage/images.html#images-processing-model),
[updating image data](https://html.spec.whatwg.org/multipage/images.html#updating-the-image-data),
[source selection](https://html.spec.whatwg.org/multipage/images.html#selecting-an-image-source)
and [source-set construction](https://html.spec.whatwg.org/multipage/images.html#creating-a-source-set-from-attributes).
See [Fetch §4.5](https://fetch.spec.whatwg.org/#http-redirect-fetch),
[response location URL](https://fetch.spec.whatwg.org/#concept-response-location-url),
[statuses](https://fetch.spec.whatwg.org/#statuses),
[RFC 9110 §§15.3.5–15.3.7](https://www.rfc-editor.org/rfc/rfc9110.html#section-15.3.5)
and [§15.4.5](https://www.rfc-editor.org/rfc/rfc9110.html#section-15.4.5).
[Fetch MIME extraction](https://fetch.spec.whatwg.org/#concept-header-extract-mime-type)
and [MIME Sniffing §8.2](https://mimesniff.spec.whatwg.org/#sniffing-in-an-image-context)
distinguish declarations from image type determination. Duplicate-field rejection,
queue limits, attachment lifetimes and restart policy are Borrowser decisions.
These references identify the intended algorithms without claiming full standards
conformance or independent verification of current external revisions.
