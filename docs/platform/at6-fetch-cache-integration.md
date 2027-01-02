# AT6 — HTTP cache policy in Fetch

Fetch applies cache policy to each effective HTTP(S) attempt. Browser supplies
the operation's cache mode and the [issuance-bound storage context](at2-storage-boundaries-and-time.md).
The session owns one bounded in-memory cache. Fetch selects the partition and
checks the admitted request against its stored representation and `Vary`
values. Redirects derive fresh attempt keys from the captured context. A
validator belongs to the attempt that selected it. Redirect responses take the
ordinary wire path, and their destinations may reuse or store representations.

This follows the [Fetch Living Standard §§2.2.5 and 4.7](https://fetch.spec.whatwg.org/#http-network-or-cache-fetch)
and [RFC 9111 §§3–4.3](https://www.rfc-editor.org/rfc/rfc9111.html#section-3).
AT6 uses the [AT3 storage rules](at3-http-cache-model.md),
[AT4 freshness rules](at4-http-cache-freshness.md), and
[AT5 validation rules](at5-http-cache-revalidation.md).

| Mode | Lookup and network | Storage |
| --- | --- | --- |
| `default` | Replay a fresh match. Revalidate a stale match when validators are usable, or make a full request. Misses go to the network. | Store an eligible completed GET 200, or apply a compatible 304 to the selected entry. |
| `no-store` | Bypass lookup. Send `Cache-Control: no-cache` and `Pragma: no-cache` on HTTP attempts. | Skip cache writes. |
| `reload` | Bypass lookup and validators. Send the same wire fields as `no-store`. | Store an eligible completed GET 200. |
| `no-cache` | Always go to the network. Send `Cache-Control: max-age=0` and use validators from a match even if it is fresh. | Apply the same retention rules as `default`. |
| `force-cache` | Replay a fresh match or a response stale through expiry or lack of an explicit lifetime. Response `no-cache` and stale `must-revalidate` still require validation. Invalid freshness metadata goes through validation or a full request. | Apply the same retention rules as `default` when Fetch uses the network. |

The default for main document navigation, history traversal, stylesheet loads,
and image loads is `default`. Tab refresh uses `reload` for the main document
request. Subresources discovered during refresh use their ordinary defaults.
Top-level document loads and subresources all go through the same Fetch worker
via the existing runtime command. Local files and HTTP(S) operations without a
usable storage key bypass local HTTP cache policy.

[AT8](at8-cookie-request-headers.md) also bypasses local cache lookup and
storage when Fetch attaches a Cookie field to the effective attempt. This
applies to all cache modes and to unconditional retries after a wire 304.

AR10's prepared native form GET request supplies `default` for the future
same-context document load. URL-encoded POST preparation supplies `no-store`.
The Fetch transport admits GET at this stage. AR11 owns sending prepared
submissions and document replacement. Cache invalidation for unsafe methods
is deferred until Fetch admits those methods.
[RFC 9111 §4.4](https://www.rfc-editor.org/rfc/rfc9111.html#section-4.4)

## Delivery and state lifetime

A local hit rebuilds response provenance for the current request and sends
the same Start, Chunk and Done events used for a network response. Fetch
streams the stored decoded bytes under the current route's limit, with the
usual cancellation checkpoints. HTTP representation fields still describe the
acquired representation. Fetch synthesizes the hit's current `Age`. If it
cannot fit the admitted header budget, Fetch uses validation or the network.
`NetworkResponseInfo::was_cached()` includes validated representations, and
`was_revalidated()` identifies the subset reused after a 304.
[RFC 9111 §§4 and 4.2.3](https://www.rfc-editor.org/rfc/rfc9111.html#section-4)

When a compatible 304 revokes storage eligibility, Fetch may fill the vacated
slot with a cacheable response to its unconditional retry. The write requires
the slot to remain empty.

Fetch collects at most 2 MiB of decoded data for storage and submits it only
after successful body completion. Chunk delivery and network or callback
execution occur outside cache locks. The session cache admits up to 16 entries,
each with the existing 2 MiB plus 32 KiB logical entry limit. At capacity, it
can replace existing keys and declines new keys. AT9 owns longer-term quota
and eviction policy. Session reset clears and retires the old cache before
publishing a new namespace. An already-issued request can finish in its
captured context while cache writes to that retired namespace are refused.

Set `BORROWSER_HTTP_CACHE_DEBUG=1` when starting the process to emit cache
diagnostics on stderr. These records contain the request ID, resource route,
cache mode, and fixed decisions for bypass, miss, replay, validation and storage. The existing
revalidation diagnostics show validator choices, response categories and
updates. These diagnostics omit URLs, header values and body bytes.

## Scope limits

`only-if-cached` is deferred until Fetch has a same-origin request mode and
cache-only miss handling. Redirect caching, multiple variants per key,
heuristic freshness, background revalidation, stale-if-error, persistence,
Cache API and Service Workers remain deferred. The standalone
`fetch_stream_revalidating` entry point retains its opt-in validation scope
for callers with a separately managed cache.
