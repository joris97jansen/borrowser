# AT5 — Conditional HTTP cache revalidation

[AT4](at4-http-cache-freshness.md) selects one completed GET representation
under the effective target's storage key and checks its `Vary` fields and
freshness. Fetch's opt-in `fetch_stream_revalidating` entry point takes a
caller-owned cache and uses the storage context captured on the request. A
matching stale representation, including one marked `no-cache`, is eligible
for revalidation. A miss or fresh match takes the ordinary network path.
[AT6](at6-fetch-cache-integration.md) integrates these validation rules into
ordinary Fetch, including redirect targets and mode-driven validation of a
fresh entry.

Fetch adds `If-None-Match` for a valid ASCII ETag and `If-Modified-Since`
for a valid Last-Modified date. It sends both when available. The conditional
attempt keeps the request's original metadata, effective URL, and partition.
The AI backend sends the fields through the normal HTTP execution path.
Redirects use the base request and derive their storage context as usual.
Without a usable validator, Fetch makes a full request and can still replace
the selected stale entry. Existing public request admission continues to
accept negotiation fields.
[RFC 9111 §4.3.1](https://www.rfc-editor.org/rfc/rfc9111.html#section-4.3.1)
· [RFC 9110 §13.2.2](https://www.rfc-editor.org/rfc/rfc9110.html#section-13.2.2)

## Applying responses

A 304 can update only the candidate selected for that exact partitioned
target. When the request sends an ETag, a returned strong tag must match the
sent strong tag exactly. A returned weak tag can match by opaque value.
Last-Modified-only validation accepts a matching timestamp or a 304 with
neither validator field, since such a response can omit Last-Modified.
Malformed, duplicated, conflicting or connection-scoped update fields can
make the 304 unusable. A 304 that cannot safely be applied triggers one
unconditional attempt. A standalone 304 retains the ordinary bodyless
Fetch behavior.
[RFC 9111 §4.3.4](https://www.rfc-editor.org/rfc/rfc9111.html#section-4.3.4)
· [RFC 9110 §15.4.5](https://www.rfc-editor.org/rfc/rfc9110.html#section-15.4.5)

The merge replaces all stored occurrences of each supplied update field and
retains the received occurrence order. The update fields are `Age`,
`Cache-Control`, `Content-Location`, `Date`, `ETag`, `Expires`,
`Last-Modified`, and `Vary`. Age and Date come from the validation exchange.
When absent, the old values are discarded and the freshness calculation uses
the new receipt time and measured response delay. The cache keeps the
representation's existing body, status, framing, coding and loader metadata.
It checks merged storage eligibility, recalculates freshness and `Vary` using
the request's negotiation fields, and enforces the existing entry budgets.
A compatible exchange whose metadata revokes storage eligibility evicts that
candidate before the unconditional retry.
[RFC 9111 §§3.1–3.2](https://www.rfc-editor.org/rfc/rfc9111.html#section-3.1)
· [RFC 9111 §4.2.3](https://www.rfc-editor.org/rfc/rfc9111.html#section-4.2.3)

Fetch supplies the updated representation as the effective 200 with the
current request's provenance and the `was_revalidated()` response fact. It
streams the stored, already decoded bytes under the current route's body
limit. A direct, fully delivered 200 replaces the selected entry when
cacheable, or removes it when ineligible. A 200 on an unconditional retry
can replace the original candidate while that candidate still exists.
Network errors, incomplete network transfers, and other statuses leave the
selected entry as it stands. In ordinary Fetch, a redirect destination gets a
separate cache decision. The original error or network response reaches the
caller. Stale-if-error and background revalidation are deferred.

A 304 refresh applies to the metadata snapshot that Fetch selected. A full
replacement or revocation can also supersede a concurrent metadata refresh
of the same body. A separately acquired body keeps its cache slot.
Network and callback execution occurs outside the cache lock.

`BORROWSER_HTTP_CACHE_DEBUG=1` enables revalidation diagnostics for the process.
They report freshness, validator field choices,
received status or error category, retry reason, and cache update outcome.
They omit URLs, header values, and body contents.
