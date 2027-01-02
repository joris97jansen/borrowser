# AT9 — Network storage quotas and lifetime

Browser supplies the storage session. Fetch uses the session handles captured
when it issues a request. The HTTP cache and cookie jar own accounting and
eviction under their respective locks.

## Budgets

| Scope | HTTP cache | Cookie jar |
| --- | --- | --- |
| Active profile namespace | 16 entries, 8 MiB | 256 cookies, 512 KiB |
| Exact storage key | 8 entries, 4 MiB | 64 cookies, 64 KiB |
| Canonical cookie domain in one network partition | | 32 cookies |

The shared persistent-mode session is the Browser shell's active profile
namespace. A private session gets isolated stores and the same bounds for its
own lifetime. Each independently constructed session has its own namespace
and budgets. The numeric profile ID labels the profile associated with it.

The cache keeps AT3's individual entry cap. Quota bytes include its logical
body, URL and key bytes, HTTP fields, and retained request values used for
`Vary`. Each entry also charges 256 bytes for fixed metadata, 48 per stored
HTTP field, 32 per `Vary` field, and 24 per retained selecting value. The cookie
jar charges retained name, value, domain, path, and key origin bytes plus 192
bytes per cookie. These are deterministic estimates of indexed store contents.
They exclude allocator slack, temporary network buffers and response bodies
already retained by active readers or loaders. Operation-level bounds remain
the responsibility of Fetch.

## Eviction

The cache validates a candidate before evicting any entry. It reclaims space
first within the candidate's storage key, then within the session. It removes
the oldest admission within each scope. Successful replacements and committed
304 updates take a new admission position and use the same byte and count
policy. Reads leave admission order alone, regardless of freshness. HTTP
reuse and validation still follow [RFC 9111 §4](https://www.rfc-editor.org/rfc/rfc9111.html#section-4).

Before processing a response's cookie fields, the jar removes expired cookies
throughout the session. Reads skip expired cookies. An incoming expired cookie
deletes its matching identity without consuming quota. Admission applies
domain, storage-key, and session limits in that order. Within each scope it
evicts the earliest last-access time, breaking ties by oldest admission. A
successful replacement preserves creation time and starts a new admission.
Only cookies actually attached to a request update last-access time.
[RFC 6265 §§5.3–5.4](https://www.rfc-editor.org/rfc/rfc6265.html#section-5.3)
describes expiration, domain limits, and access ordering. The storage-key
quota and partition-scoped domain limit are Borrowser policies.

## Clearing and diagnostics

`StorageSession::clear_network_storage` accepts both stores, cache alone, or
cookies alone, either across the session or for an exact `StorageKey`.
Cookie clearing uses the recorded source key even if a Domain cookie can
also be attached to a different target origin in the same partition.
A key from another namespace has no effect. Clearing returns the number and
estimated bytes of entries removed from each store. A clear preserves the
session identity, clock and untouched entries. It retires the affected store
handles and transfers any survivors in order to the replacement handles.
Earlier requests cannot update the replacement store, even for an unaffected
key in that store. Operations can finish with data they already acquired.

`StorageSession::network_storage_debug_snapshot` exposes budgets, live usage,
and lifetime counts for quota eviction, expired cookie eviction, and clearing.
An optional key scopes the usage fields. Counters stay session-wide. The
snapshot and clear result expose no URLs, cookie fields, or raw session IDs.

Reset starts a fresh namespace and resets the fixed clock and counters.
Dropping the final session handle retires both stores even if issued requests
still hold their contexts. Private mode discards both stores at that boundary
and isolates their contents from persistent profile state. Persistent mode expresses
durability eligibility for a future backend. Both modes are in memory.
Profile discovery, shared budgets across independent runtimes, disk storage,
restart recovery, and a profile management UI are deferred.
