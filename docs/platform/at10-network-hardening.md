# AT10 — HTTP request and response hardening

Fetch owns attempt policy, ordered redirects, content decoding and terminal
events. The HTTP/1.x backend bounds the serialized request, parses bounded
response heads and transfer framing, and preserves typed transport causes.
Browser consumes the typed outcome and any acquired response facts.

## HTTP heads and generated fields

| Boundary | Inclusive limit |
| --- | --- |
| Typed request or response field list | 64 occurrences, 256 bytes per name, 8 KiB per value, 64 KiB for the list including `name: value\r\n` overhead |
| Serialized request head | 64 KiB including request line, emitted fields and blank line, with at most 64 fields, 256 bytes per name and 8 KiB per value |
| Received response head | 64 KiB including status line, field lines and blank line, with at most 10 KiB per line and a parser ceiling of 100 field occurrences |

The response adapter enforces the typed field-list limits before Fetch sees the
head. Repeated fields count individually at both boundaries. The numerical
limits are local policy. Field grammar and recipient behavior follow
[RFC 9110 §§5.1–5.5](https://www.rfc-editor.org/rfc/rfc9110.html#section-5)
and [RFC 9112 §§2.1, 5 and 8](https://www.rfc-editor.org/rfc/rfc9112.html#section-2.1).

The request serializer checks the wire head before socket acquisition. Its
budget includes the serialized request target, `Host`, `User-Agent`,
`Accept`, `Accept-Encoding`, and any admitted cookie, cache directive or
conditional field. Fetch supplies `Accept: */*` when absent and advertises
`Accept-Encoding: gzip`. The client policy supplies `Borrowser/<version>`
by default. The serializer rejects control bytes other than horizontal tab
in field values, including the configured user agent. Producer admission
already rejects invalid field names or values and accepts only single
`Accept` and `Accept-Language` fields. Fetch attaches cookies selected by
[AT8](at8-cookie-request-headers.md) from validated cookie pairs and
reselects them for the current hop. Wire limits apply after all those
fields are selected.

Each network attempt, including a redirect target or a conditional request,
uses these limits. Fetch continues to admit only HTTP(S) redirect targets
without URL credentials, follows at most 20 redirects and drops unfinished
intermediate readers. A target rejected during acquisition retains the
previously admitted response and entered history.
[WHATWG Fetch §4.5](https://fetch.spec.whatwg.org/#http-redirect-fetch) and
[AI6](ai6-redirect-handling-limits-final-url.md) describe redirect traversal.

## Transfer and decoding

| Resource | Content bytes after transfer framing | Delivered bytes after content decoding |
| --- | ---: | ---: |
| Document | 20 MiB | 10 MiB |
| Stylesheet | 4 MiB | 2 MiB |
| Image | 40 MiB | 20 MiB |

Fetch supports identity and one gzip coding, including `x-gzip` and
concatenated gzip members. Brotli, deflate and coding stacks fail with
`UnsupportedEncoding` for responses that deliver content. Invalid coding
grammar fails with `MalformedResponse`. Incomplete or corrupt gzip content
fails with `ContentDecoding` when the decoder itself detects the error.
Content coding and HTTP transfer framing are distinct.
[RFC 9110 §8.4](https://www.rfc-editor.org/rfc/rfc9110.html#section-8.4).

The encoded budget bounds the input to the decoder and the delivered budget
bounds expansion across the complete response, including all gzip members.
Fetch streams fixed-size chunks and needs verified completion even at the
exact byte limit. A submitted Content-Length neither allocates a body buffer
nor proves completion. The backend separately caps chunk framing at 1 MiB,
metadata lines at 8 KiB, and trailers at 64 KiB and 64 fields. Null-body
responses follow the existing
[AI5 rules](ai5-real-http-response-acquisition-and-bounded-body-integrity.md).

## Failure and timing contracts

- Byte excess produces `ResourceLimit(RequestHead)` or
  `ResourceLimit(ResponseHead)`. Excess field counts produce
  `ResourceLimit(RequestHeaderCount)` or `ResourceLimit(ResponseHeaderCount)`.
  Encoded body, delivered body and transfer metadata excess retain their
  separate resource-limit domains.
- Invalid outbound wire field values produce `InvalidRequestHeader`. Invalid
  response syntax and a clean EOF after the start of an incomplete head
  produce `MalformedResponse`. A peer that closes before sending any head
  yields `ConnectionFailure`. Concrete I/O errors retain their own category.
- Backend DNS, connection, timeout and TLS failures are classified from
  typed causes. `TlsFailure` includes certificate and handshake errors.
  An unclassified backend acquisition produces `Backend`.
- Defaults are 15 seconds for TCP connect and 30 seconds each for blocking
  read and write operations. These are operation bounds. Fetch has no
  whole-request deadline or bounded DNS resolver deadline. Cancellation
  uses the navigation token at acquisition, redirect and body-read
  checkpoints. Blocking DNS, connect, handshake and socket I/O can finish
  before the worker observes cancellation. See the [AI7 timing
  contract](ai7-network-errors-cancellation-timeouts-resource-failures.md#cancellation-timeouts-and-delivery).
- Failures settle through one terminal error. Head rejection emits no
  `Start` for that response, and body failures retain acquired metadata
  and delivered progress. Network logs and event Debug output expose the
  typed failure stage or category with fixed diagnostics and redacted
  request and response contents.

The wire budgets apply to each real network attempt. Cache replay and fake
acquisition use admitted metadata and shared body processing, with no wire
head to parse or serialize. An application-wide concurrency budget, general
URL admission limits, immediate interruption of blocked operations, and
broader HTTP and browser security policy remain separate work.
