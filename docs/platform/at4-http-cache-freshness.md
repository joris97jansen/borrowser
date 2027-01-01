# AT4 — HTTP cache freshness and representation selection

The HTTP cache in `net` parses metadata from an admitted, completed response and
selects the stored representation against the effective request. Fetch supplies
the [partitioned key](at3-http-cache-model.md), request fields and time from the
[captured storage clock](at2-storage-boundaries-and-time.md).

## Freshness and validators

The response's Cache-Control members span all field occurrences. Directive
names are ASCII case-insensitive. `max-age` accepts decimal digits in token or
quoted form. `no-store` and `private` retain the AT3 storage exclusions.
`no-cache` always yields a stale match that requires validation, including
qualified forms and responses whose age is within their lifetime.
`must-revalidate` and `public` are retained as metadata. Stale replay is
unavailable, and `public` leaves the existing storage restrictions in force.
Unknown extensions such as `immutable` and `stale-while-revalidate` have no
effect. Invalid directive syntax rejects storage since an ambiguous quoted
value can hide a restrictive directive.

The lifetime comes from `max-age` first, then from `Expires` minus the origin's
`Date` (or receipt time when Date is absent). Negative lifetimes are zero.
An invalid or duplicate `max-age` gives a stale match without falling back to
Expires. An invalid or duplicate `Expires`, including `Expires: 0`, is expired
when Expires supplies the lifetime. Invalid or duplicate Date forces a stale
match. No explicit lifetime means the entry starts stale. There is no
heuristic freshness.

The cache uses the [RFC 9111 §4.2](https://www.rfc-editor.org/rfc/rfc9111.html#section-4.2)
calculation. Initial age is the larger of apparent age (`response_time - Date`)
and `Age + response_delay`, where the delay is the interval from request to
response. Current age adds the time since response receipt. Receipt falls back
to insertion time, and delay is zero when request time is unavailable.
Negative intervals are clamped to zero, and age cannot fall below its value
at insertion. `Age` takes the first comma-separated member of the first field
line. An invalid member is ignored for arithmetic. Parsed delta-seconds
saturate at 2³¹. An entry is fresh only while its current age is strictly
below its explicit lifetime and the metadata allows it.
[RFC 9111 §§1.2.2, 5.1–5.3](https://www.rfc-editor.org/rfc/rfc9111.html#section-5.1)

Date, Expires, and Last-Modified support the UTC IMF-fixdate form with
case-insensitive weekday, month and GMT tokens. The parser checks calendar
dates and weekday consistency. Obsolete HTTP-date forms and leap seconds
are deferred. ETag supports one valid strong or weak entity tag.
Last-Modified exposes one valid timestamp and its original validator value.
Malformed or duplicate validators remain in the admitted header list and are
unavailable as validators.
[RFC 9110 §§5.6.7 and 8.8](https://www.rfc-editor.org/rfc/rfc9110.html#section-5.6.7)

## Representation matching and diagnostics

`Vary` gathers field names from all occurrences, ignores empty list members,
and deduplicates names case-insensitively. The supported names are
`Accept` and `Accept-Language`, which Fetch can supply from its admitted
request. Matching compares values in occurrence order after removing outer
spaces and tabs. A missing field only matches another missing field. The cache
does not infer equivalence from different list encodings or perform
field-specific value normalization. A wildcard, unsupported field name
(including backend-generated request fields), or malformed member rejects
storage. The retained selecting values count against the entry's logical byte
limit. Storage keeps one candidate per base key.
[RFC 9111 §4.1](https://www.rfc-editor.org/rfc/rfc9111.html#section-4.1)

A missing key or a representation mismatch returns a typed miss, including the
first mismatched name from the supported request fields. A match returns the
entry with its freshness state, lifetime source, age inputs and matched field
count. The same decision types provide deterministic debug output without URL
contents, request values, validator values or body bytes.
[AT5](at5-http-cache-revalidation.md) covers conditional requests and 304 updates.
AT6 covers Fetch cache modes and delivery of fresh representations.
