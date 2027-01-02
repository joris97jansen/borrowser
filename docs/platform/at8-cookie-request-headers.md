# AT8 — Cookie selection for Fetch requests

Fetch applies the request's `CredentialsMode` on each HTTP(S) attempt. The
Browser captures the [session and top-level storage context](at2-storage-boundaries-and-time.md)
at issuance. The Cookie Jar owns matching and serialization. Fetch sends the
result as an internal wire header. Producer admission continues to accept only
negotiation fields, and document, stylesheet, image and form loaders supply
their ordinary typed requests to Fetch.

| Mode | On each attempt |
| --- | --- |
| `Omit` | Suppress outgoing cookies and ignore `Set-Cookie`. |
| `SameOrigin` | Require the effective URL's origin to equal the captured requesting origin. This is the default for stylesheet, image and poster loads. |
| `Include` | Allow cookie selection across origins within the captured partition. This is the default for document, link, and native GET form navigations. |

Both credentialed modes require a usable storage key. They also retain the
[AT7 response storage gate](at7-cookie-storage.md) for wire heads on navigations
and same-origin document resources. Cross-origin subresource responses remain
outside response-cookie admission even with `Include`.

## Selection

- The effective storage key selects the jar's exact session and AT2 network
  partition. Within that partition, domain and path rules determine scope. The
  stored source origin is provenance, so port differences alone do not
  prevent a match. Each navigation hop uses its destination's partition.
- Host-only cookies require the canonical host to match exactly. Domain
  cookies also allow a dot-delimited DNS subdomain. A path matches exactly or
  at a slash boundary. Matching uses the normalized URL path.
- Secure cookies require HTTPS. Expiration uses the session clock and excludes
  entries whose expiry is at or before selection. HttpOnly cookies are eligible
  for HTTP retrieval. Any future non-HTTP retrieval must exclude them.
- SameSite uses the requesting document's scheme and registrable domain from
  the Cargo-locked Public Suffix List, with exact host fallback for IP or
  unregistrable hosts. An address-bar navigation starts with its initial URL's
  site. A cross-site hop keeps the redirect chain cross-site, including a
  return to the original site. `Strict` requires a same-site context. `Lax`
  and `Default` also allow cross-site top-level GETs, including native GET form
  submission. `None` allows cross-site selection subject to Secure and the
  other matching rules. For reload and history traversal, Borrowser uses the
  cross-site top-level GET rule because history does not retain the original
  request's cookie context.
- Fetch serializes one `Cookie` field with `; ` between pairs. Ordering is by
  decreasing path length, increasing creation time, then name, domain and
  host-only flag to break ties. The jar skips individual pairs that would
  exceed the 8 KiB field value limit, and updates last access for the pairs it
  serializes. An empty selection produces no field.

Borrowser scopes the algorithms to its top-level static context and GET subset.
[RFC 10025 §§5.1.4, 5.2 and 5.8](https://www.rfc-editor.org/rfc/rfc10025.html#section-5.8) ·
[Fetch cookie infrastructure](https://fetch.spec.whatwg.org/#cookie-infrastructure) ·
[HTML site derivation](https://html.spec.whatwg.org/multipage/browsers.html#obtain-a-site)

## Cache and diagnostics

Fetch computes the Cookie field before choosing local cache reuse. A request
carrying cookies bypasses cache lookup, validators, and storage because the
cache has no credential variant. A local hit has no Cookie field to send and
does not update cookie access times or replay response-cookie side effects.
Redirects and unconditional retries recompute selection from the captured jar,
including any cookie accepted from the preceding response head.

`BORROWSER_COOKIE_DEBUG=1` emits bounded `attach` decisions for each attempt
and `store` decisions for response-cookie processing. Attachment records report
credential or context skips, retired sessions, inclusions, and first matching
exclusion reasons. They omit cookie names and values, domains, paths, and URLs.

The storage partition remains the exact AT2 top-level origin. Broader site
partitioning, nested or worker contexts, precise SameSite provenance for
history and reload, unsafe methods, script access, persistence and eviction
policy remain deferred.
