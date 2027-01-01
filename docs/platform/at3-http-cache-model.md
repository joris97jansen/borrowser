# AT3 — HTTP cache entries, keys and storage

The `net` HTTP cache owns in-memory entries and their storage decisions. A key
combines the [AT2 storage key](at2-storage-boundaries-and-time.md), the effective
HTTP request method, and AH's fragmentless normalized retrieval URL, including
the query. Key construction requires an explicit storage context and an HTTP(S)
target whose origin matches that context. Fetch supplies the key for the
effective attempt, including the partition it derives at a redirect. The store
keys the final response solely by that attempt's target.

The key follows [RFC 9111 §2](https://www.rfc-editor.org/rfc/rfc9111.html#section-2)
and [RFC 9110 §7.1](https://www.rfc-editor.org/rfc/rfc9110.html#section-7.1).
Borrowser narrows [RFC 9111 §3 storage eligibility](https://www.rfc-editor.org/rfc/rfc9111.html#section-3)
to the following subset.

| Input | AT3 decision |
| --- | --- |
| GET with HTTP 200 | Eligible after successful Fetch completion and the checks below. |
| HEAD, POST, or any other method | Key construction rejects the method. |
| Other status, including 206 and standalone 304 | Storage rejects the response. |
| Missing or invalid response URL, or a different retrieval URL | Storage rejects the response. |
| Range request or Content-Range response | Storage rejects partial representations. |
| Authorization request or Set-Cookie response | Storage rejects the exchange until credential and cookie policy are integrated. |
| Request or response `no-store`, response `private` | Storage rejects the exchange even when other directives appear. Qualified `private` is treated as applying to the whole response. |
| Response `no-cache` | Storage records the requirement to revalidate. Qualified `no-cache` is treated as applying to the whole response. |

Insertion requires a Fetch `Done` event and the collected delivered bytes for
that operation. Storage rejects length mismatches and incomplete results.
The cache bounds the delivered body to 2 MiB and the logical
entry size to 2 MiB plus 32 KiB, both inclusive. Logical size counts the body,
admitted response header bytes (including field syntax overhead), fragmentless
request URL, complete response URL, and the serialized target and top-level
origins. It excludes allocator and fixed Rust object overhead. Rejection
precedes copying the response headers or body into the store.

An entry carries the response status, admitted header fields, delivered body,
final URL, explicit stored time, optional response time, and byte counts.
Delivered bytes follow the AI completion contract. Stored `Content-Encoding`
and `Content-Length` fields remain facts about the acquired response. The
entry exposes raw ETag, Last-Modified and Vary field occurrences in order.
The response headers retain Cache-Control, Date, Age and Expires for future
freshness calculation. The store replaces a previous entry only after a new
entry qualifies under the same key.

A typed hit reports the presence of one candidate for an exact key. Fetch
reuse requires the separate selection and validation rules in
[RFC 9111 §§4–4.1](https://www.rfc-editor.org/rfc/rfc9111.html#section-4).
AT4 adds age and freshness calculation, validator interpretation, and
`Vary` matching including `Vary: *`. AT5 adds conditional revalidation, and
AT6 connects the store to Fetch and the loaders, including decisions based on
request headers and replay of delivered representations. Aggregate quotas,
eviction, clearing, and persistence are AT9 work. AT3 exercises the component
through deterministic networking tests. Debug output exposes keys, hit or miss,
and storage rejections using redacted identities and fixed decision labels.
