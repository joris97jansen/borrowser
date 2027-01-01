# AR11 native form loading and interaction observations

[AR11 (#1227)](https://github.com/joris97jansen/borrowser/issues/1227)
connects native submitter activation in the current static document to the
existing AJ top-level document loader.

## Request handoff and replacement

[AR10](ar10-native-form-submission.md) supplies validated form data, the
resolved action and the initiating document context. Browser queues a
bodyless HTTP(S) GET using the existing request ID reservation and
top-level storage context. The Fetch purpose is `FormAction`, with the
`Html` execution route. Fetch keeps the original URL and initiating URL and
origin. The HTTP retrieval key omits the fragment. A GET destination that
has a fragment and matches the active URL apart from that fragment follows
the existing same-document navigation path. It reports `SameDocument` and
keeps the active document without fetching. An exact fragmentless match
queues a document request.

An empty effective target or ASCII case-insensitive `_self` uses the
current tab. Other targets are rejected by AR10, including named
contexts, `_blank`, `_parent` and `_top`. URL-encoded POST still produces
the AR10 typed payload and reports `PostDeferred` at handoff. No request
is queued because Fetch has no body-bearing method. Validation,
unsupported attributes, action errors and queue rejection preserve the
active document and any older pending request.

A queued request supersedes an older pending navigation. The active
document, live control state, focus, history and retained artifacts remain
available while fetching. AJ3 selects the outcome:

- An eligible HTML response starts the parser and replaces the active
  document using the existing deferred history handling. An exact URL match
  replaces the current entry. Other cross-document results append an entry.
  New control state comes from the new DOM. The old input, style, layout, paint and pending
  rendering state are retired.
- A pre-admission network error or rejected response leaves the active
  document, interaction state and history intact. The status shows the
  typed navigation failure alongside the current document. A successful
  204 or 205 also preserves the document under the existing AJ policy.
- Once an eligible response activates, a later transfer or parser failure
  follows AJ's admitted-document failure behavior and permitted preview.
  There is no rollback to the old document. Late events for retired
  requests cannot replace the active document.

The retained render identity allocator keeps the previous domain number
when it clears the old identities. The next DOM replacement advances that
number, including when both documents use the same DOM node IDs.

## Interaction evidence

The existing AR paint invalidation is queued for native input changes.
CSS-dependent control or focus changes also dirty retained style before
frame preparation. CSS owns selector evaluation and downstream style
impact. Paint-only work can reuse retained style and layout.

`make conformance-interaction` runs two AG fixtures through the production
native command, parser and frame paths. They cover text entry, checkbox and
radio changes, option selection, sequential focus, validation, an encoded
GET and replacement HTML. Each fixture declares its initial HTML and optional
replacement HTML inside its `interaction` metadata. The Chromium artifact
inventory lists static phase inputs.

The fixtures supply local response evidence. The Browser loopback test
independently exercises pointer activation, HTTP and the runtime parser.
Existing AR8 tests cover CSS focus and control-dependent style and paint.

Snapshots record the command, changed control/focus rows, pending dirty
state and work plan, actual frame execution, submission handoff and
replacement request/domain. The request comparison uses only authored
fixture URLs. Engine diagnostics emit structural URL metadata and retain
the purpose and method while redacting authored names, values, URL
components and POST payloads. These are internal regression contracts.

Full navigation and session history, multiple browsing contexts, form
submission events, and POST transport remain deferred. The loader reuses
AJ's current replacement and response policy. It does not implement the
full browsing-context selection and planned-navigation algorithms.

Specification references are the WHATWG HTML Living Standard
[§4.10.19.6](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#form-submission-attributes),
[§4.10.22.3](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#form-submission-algorithm)
and [§7.4.2](https://html.spec.whatwg.org/multipage/browsing-the-web.html#navigate),
consulted on 1 January 2027.
