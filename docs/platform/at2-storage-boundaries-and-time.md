# AT2 — Storage boundaries and time

AT2 gives Browser and Fetch typed namespace and time inputs for later cache and
cookie policy. Browser selects the profile and session. The shell shares one
persistent-mode session across its tabs. A standalone tab owns its session or
receives an explicit shared session at construction.

## Keys and request context

A network partition key contains the captured session boundary and the
normalized top-level HTTP(S) origin. A storage key adds the effective target
HTTP(S) origin. AH owns origin derivation, normalization, equality and hashing.
The keys never use URL paths, queries, fragments, credentials or origin display
strings. Origin scope includes the scheme, host and effective port. This is a
conservative top-level origin partition pending schemeful registrable-domain
site support.

| Request | Top-level input | Target input |
| --- | --- | --- |
| Top-level document, link, native GET form, reload or history navigation | Origin of the effective HTTP(S) destination of each attempt | Same as the top-level input |
| Stylesheet, image, or poster in a committed top-level document | Retained AH origin of that document after redirects | Origin of the effective HTTP(S) destination of each attempt |
| Local file, or HTTP(S) subresource with missing or opaque document origin | No reusable key | No reusable key |
| Direct Fetch request without Browser context | No reusable key | No reusable key |

Same-origin document and subresource requests within one session use equal keys.
A cross-origin subresource shares the document's network partition and gets a
different storage key. Loading the same cross-origin URL from two distinct
top-level origins yields separate partitions. A document's base URL changes
reference resolution independently of its retained top-level origin. Fetch
preserves the captured session and subresource top-level origin across redirects
and derives the target origin from each admitted attempt. Key availability
leaves request admission and transport behavior as defined by AI.

This follows the separation between top-level partition selection and target
origin identity described in the [Fetch Living Standard §2.7–2.8](https://fetch.spec.whatwg.org/#network-partition-keys).
The narrower top-level origin input differs from [HTML's site algorithm](https://html.spec.whatwg.org/multipage/browsers.html#obtain-a-site).
AT2's internal storage key adds partition and session inputs to the origin and
has no browser-facing Storage API semantics. See the [Storage Living Standard
§4.2](https://storage.spec.whatwg.org/#storage-keys) for web storage key semantics.

## Session lifetime and time

Each session starts with a distinct namespace, even if another session belongs
to the same profile. Persistent mode expresses eligibility for future
durability. Ephemeral mode represents a private lifetime without writeback.
Both modes use in-memory identity in AT2. The identity belongs to the captured
namespace for its lifetime and has no persistent representation.

Browser supplies an issuance-bound storage context. Its clock returns
`SystemTime` so cache freshness and age, HTTP dates, cookie expiration and eviction
metadata can use the same time input. Cache age arithmetic belongs to the cache
under [RFC 9111 §4.2](https://www.rfc-editor.org/rfc/rfc9111.html#section-4.2).
Production reads system wall time. Tests may supply an initial instant and
advance it by a nonnegative duration. Zero duration leaves time and keys equal,
and overflow leaves time unchanged. The clock is independent of transport
timeouts and cancellation.

Reset replaces the current namespace for every holder of the session. The new
namespace uses the original profile and mode and restarts a fixed clock at its
initial instant. Previously issued requests retain the retired identity and
clock. Their keys cannot match entries in the new namespace. Reset retires
both the [HTTP cache](at6-fetch-cache-integration.md) and the
[Cookie Jar](at7-cookie-storage.md), clearing entries and rejecting late writes.
Release of the final session handle retires both stores. Captured contexts can
keep their retired namespace alive until issued work finishes.

`FetchRequest::storage_debug_snapshot` reports the captured profile, mode,
context, structural key facts and Unix time. It omits origin host values,
ports, URL contents and session identity. Fixed time produces repeatable
observations and leaves generic request Debug independent of wall time.

## Follow-up scope

See [AT6](at6-fetch-cache-integration.md) and [AT8](at8-cookie-request-headers.md)
for how Fetch uses these keys for HTTP reuse and cookie credentials.
[AT9](at9-network-storage-quotas.md) covers storage quotas, eviction and selective
clearing. On-disk persistence remains deferred. Schemeful
registrable-domain partitioning, nested contexts, browser profile UI and web
storage APIs remain outside AT2.
