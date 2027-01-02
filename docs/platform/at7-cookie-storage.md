# AT7 — Set-Cookie parsing and session storage

Fetch processes each `Set-Cookie` field in wire order after accepting an HTTP(S)
response head whose retrieval URL matches the effective attempt. This includes
redirect and wire 304 responses. Local cache hits skip response-cookie processing.
Body completion and HTTP cache mode are independent of this head operation.
Fetch uses the [AT2 captured context](at2-storage-boundaries-and-time.md) to
allow top-level navigation responses and same-origin document resources.
Missing context, cross-origin resources, and responses already cancelled at
head processing skip storage. Redirects derive their own attempt key.

The Cookie Jar owns field parsing, admission, replacement, and expiration.
There is one bounded jar per storage session. Its replacement identity is
the network partition, name, canonical domain, host-only flag, and path.
A cookie also records the source HTTP origin, including the scheme and
effective port. The storage key supplies the origin and partition. The jar
retains the effective cookie path for cookie scope. Reset and release of the
last session handle clear and retire the captured jar before late responses
can write to it.

| Input | AT7 behavior |
| --- | --- |
| Name and value | Require a nonempty HTTP token name and an RFC 6265 `cookie-octet` value. Trim boundary space and tabs. Preserve valid outer quotes and accept an empty value. Invalid pairs are rejected independently of other fields. |
| `Domain` | Ignore an empty attribute. Require ASCII DNS labels, accept A-label spelling and a single leading dot, and fold ASCII case. A domain must equal the HTTP host or match a dot-delimited parent of a DNS host. Reject malformed, mismatching and IP-domain attributes. Use the Cargo-locked Public Suffix List, including private entries, to reject a parent public suffix. An exact public-suffix host can store a host-only cookie. Without `Domain`, use the canonical host with host-only scope. |
| `Path` | Use a visible ASCII slash-prefixed value of at most 1,024 bytes (spaces permitted). Ignore oversized attributes. An absent, empty or otherwise invalid path uses the portion of the normalized URL path before the last slash, or `/` for the root or a single segment. Reject an oversized derived path. |
| `Expires` | Parse the RFC 6265 date token format, including common legacy dates and two-digit years. Invalid dates are ignored. |
| `Max-Age` | Parse an optionally negative decimal integer. A valid value overrides `Expires` regardless of order. Zero and negative values expire immediately. An invalid value is ignored. |
| `Secure` and `HttpOnly` | A present flag sets the corresponding field. Secure cookies require HTTPS, including on loopback. A nonsecure HTTP response cannot overlay a Secure cookie of the same name within the relevant partition, domain and path scope. HttpOnly is retained for request selection and future API isolation. |
| `SameSite` | Store `Strict`, `Lax`, `None` or `Default`. Missing and unknown values use `Default`, the distinct state for Lax-by-default selection. `None` requires `Secure`. |
| Prefixes | `__Secure-` requires `Secure`. `__Host-` also requires explicit `Path=/` and host-only scope with no nonempty `Domain` attribute. Both prefix checks are case-insensitive. |

Attribute names are case-insensitive. Attribute values over 1,024 bytes are
ignored. Later recognized values replace earlier ones according to the rules
above. Unknown attributes are ignored. The parser
preserves commas inside each field, including the comma in `Expires`.
The jar rejects fields over 4,096 bytes and holds at most 256 live entries across
the session. Expired entries are swept before a storage operation. An incoming
expired cookie removes only its matching entry, even at capacity. At capacity,
the jar can replace an existing entry and declines a new identity.

An accepted field initializes last-access time from the storage clock. A
replacement preserves the original creation time. A valid `Expires` or
`Max-Age` creates a persistent cookie with a lifetime capped at 400 days.
Expiration at or before the captured clock time is effective immediately.
A field without either valid expiry attribute creates a session cookie. Both
classes are memory-only and are discarded on session reset or teardown.

Set `BORROWSER_COOKIE_DEBUG=1` to emit request-correlated storage decisions on
stderr. Records report eligibility skips, parse failures, policy rejections,
new or replaced entries, immediate expiration and expired-entry counts. They
omit raw fields, cookie names and values, domains, paths, and URLs.

See [AT8](at8-cookie-request-headers.md) for request `Cookie` construction,
credential modes, and SameSite request policy. AT9 owns expanded quotas, discretionary eviction, selective
clearing, and persistence policy. This is a conservative input subset that
rejects non-token names and values outside the RFC 6265 server grammar. Unicode
Domain attribute conversion, CHIPS, schemeful-site partitioning and script or
disk access remain deferred.

[RFC 6265 §4.1.1](https://www.rfc-editor.org/rfc/rfc6265.html#section-4.1.1) ·
[RFC 6265 §§5.1–5.3](https://www.rfc-editor.org/rfc/rfc6265.html#section-5) ·
[RFC 6265bis draft 22 §§5.5–5.7](https://datatracker.ietf.org/doc/html/draft-ietf-httpbis-rfc6265bis-22#section-5.5)
