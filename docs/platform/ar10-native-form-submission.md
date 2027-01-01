# AR10 native form data and submission requests

[AR10 (#1226)](https://github.com/joris97jansen/borrowser/issues/1226)
prepares a typed request when a native submit button or submit input is
activated in the committed tab document. The attempt identifies the owning
form and the actual submitter. It carries a prepared request or a typed
rejection.

HTML supplies the effective submission attributes and constructs entries
using the committed form owner and live facts supplied by Browser. Browser
applies AR9 validation, supplies the document address and origin, and builds
the intent consumed by [AR11 loading](ar11-native-form-loading.md). AH
resolves the action and replaces the query for GET. Request preparation
leaves the active document, history and network bus untouched.

## Successful controls and validation

The entry list follows document tree order, including controls associated
through `form` outside the form. It preserves empty values and repeated names.
Controls without a nonempty name, disabled controls and controls inside a
`datalist` contribute no entries. Disabled fieldsets use the existing first
legend exception.

- Text-like inputs, number inputs and textareas contribute their current value.
  Enabled readonly fields can contribute.
- Checked checkboxes and radios use their reflected value, or `on` if absent.
- Eligible selects contribute each selected, enabled option in option order
  at the select's position. Option values use `value` or the HTML option text.
- Hidden inputs contribute their reflected value. A hidden input named
  `_charset_` (ASCII case-insensitive) contributes `UTF-8`.
- Only the activated submit button or submit input contributes its button
  value. A submit input with a missing `value` uses Borrowser's default
  `Submit` label, following the default-label fallback in other engines.
  An explicitly empty value and a `button` with no value both contribute an
  empty value. [Chromium](https://github.com/chromium/chromium/blob/main/third_party/blink/renderer/core/html/forms/submit_input_type.cc)
  · [WebKit](https://github.com/WebKit/WebKit/blob/main/Source/WebCore/html/SubmitInputType.cpp)
- Recognized unsupported states such as file and image inputs contribute
  no entries.

[AR9 validation](ar9-constraint-validation.md) checks the owning form before
action resolution or entry construction. A rejected attempt contains invalid
control IDs in document tree order, including unnamed candidates. Form
`novalidate` and submitter `formnovalidate` bypass this check without changing
the underlying validity.

## Request preparation

Submitter `formaction`, `formmethod`, `formenctype` and `formtarget` override the
corresponding form attributes when present. Missing or invalid method and
encoding keywords default to GET and URL-encoded respectively. An absent
target can inherit the first ordinary HTML `base[target]`. Only an empty target
or ASCII case-insensitive `_self` is supported at this boundary.

Missing or exactly empty actions use the current document URL, even when a
base element is present. Nonempty actions, including whitespace, resolve
through AH against the active document base. A parse failure, a non-HTTP(S)
scheme, or URL credentials produce distinct rejections. Recoverable
addressing diagnostics accompany the prepared request.

GET replaces the entire query, including with an explicit empty query when
the entry list is empty, and preserves the fragment. GET uses URL encoding
regardless of `enctype`. URL-encoded POST keeps the action query and fragment
and carries the encoded body with `application/x-www-form-urlencoded`.
Both use the project's pinned URL serializer after normalizing line endings
in names and values to CRLF. Form encoding is always UTF-8. Legacy
`accept-charset` encodings are deferred.

An attempt may contain up to 16,384 entries and 1 MiB of UTF-8 name and value
bytes before CRLF conversion and percent encoding. An excess rejects the
attempt without returning a partial request. Internal diagnostics expose the
request kind, structural URL, action diagnostic count, bounded ordered entry
sources or validation failures. Names, values and encoded payload stay redacted.

## Deferred behavior

Multipart and plain-text POST, `method=dialog`, non-self browsing targets,
non-HTTP(S) actions, implicit Enter submission, `dirname` entries, textarea
hard wrapping, file values and image submit coordinates remain deferred.
[AR11](ar11-native-form-loading.md) defines document-load handoff and
replacement, including the POST transport deferral. [AT6](at6-fetch-cache-integration.md)
supplies the default HTTP cache policy for GET and the no-store policy for
prepared POST requests. Submit and formdata events and full navigation/history
remain deferred.

Specification references are the WHATWG HTML Living Standard
[§4.10.19.6](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#form-submission-attributes),
[§4.10.22.3–7](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#form-submission-algorithm),
and [§4.2.3](https://html.spec.whatwg.org/multipage/semantics.html#the-base-element),
and the WHATWG URL Living Standard
[§5.2](https://url.spec.whatwg.org/#concept-urlencoded-serializer),
consulted on 1 January 2027.
