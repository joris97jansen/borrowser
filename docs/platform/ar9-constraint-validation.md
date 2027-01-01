# AR9 native constraint validation

[AR9 (#1225)](https://github.com/joris97jansen/borrowser/issues/1225)
evaluates constraints on the supported no-JavaScript form controls.

HTML derives constraint metadata and validation candidacy from the committed
tree. Browser supplies the current control values, radio group checkedness
and select selectedness. The addressing subsystem qualifies URL values
without a base or I/O.

| Control | Supported checks |
| --- | --- |
| Text, search, tel, password and textarea | Required value and user-edited minimum and maximum length. |
| Email | The text checks plus the HTML address grammar, applied to each token for `multiple`. |
| URL | The text checks plus absolute URL parsing without a base or a reported addressing diagnostic. |
| Number | Required value and numeric `min` and `max`. Empty values have no numeric range failure. |
| Checkbox | Required checkedness. |
| Radio | Any required group member requires one checked member. Groups reuse the live form owner and name rules. Unnamed radios are independent. |
| Select | Required selectedness. The first empty-valued option outside an optgroup is a placeholder for a select of display size one. A selected option other than the placeholder satisfies the requirement, including a disabled option. |
| Submit buttons | Eligible submit buttons satisfy their supported constraints. |

Disabled controls (including fieldset inheritance), controls with a
`datalist` ancestor, readonly textarea and inputs with a `readonly`
attribute are barred. The input attribute bars validation even on input
types that ignore it for editing. Hidden inputs, reset and plain buttons,
and options have no candidate validity. Recognized but unsupported input
types have a distinct exclusion reason. Disabled radios still contribute
their required attribute and checkedness to their group.

Length checks count UTF-16 code units in the current value after existing
control normalization. They run when a user edit last changed the value.
An authored default or changed internal assignment has no length failure.
A reset clears the edit provenance even when the value equals its default.
Numeric bounds use the HTML floating-point attribute parser and ignore
unparseable or nonfinite bounds.

Browser evaluates each control once per projection. Form validity
summarizes candidate controls by form owner, including explicitly associated
controls outside the form. The invalid control IDs are kept in document
tree order for later submission use. Fieldsets instead summarize candidate
descendants, including those owned by a different form. The CSS state
provider computes this projection lazily on the first validity match of a
style pass. Existing retained invalidation covers live edits, activation,
reset and committed DOM changes. Layout and Paint receive the resulting
computed style through the existing pipeline.

The bounded `FormValidity` debug snapshot reports candidate flags and
ordered reasons, barred or unsupported controls, per-form invalid counts
and fieldset validity. It follows committed tree order and excludes authored
names and values. The format is an internal regression contract.

Pattern requires ECMAScript Unicode Sets regular expressions. Numeric
`step`, type-specific numeric editing and bad-input state, date-like and
other unsupported input states, email IDN display conversion, and complete
URL syntax validation beyond addressing's reported diagnostics are
deferred. AR9 has no custom error, validation messages, invalid events or
JavaScript validation API. AR10 applies validation and applicable bypass
rules at the submission boundary.

Specification references are the WHATWG HTML Living Standard
[§4.10.5](https://html.spec.whatwg.org/multipage/input.html#the-input-element),
[§4.10.7](https://html.spec.whatwg.org/multipage/form-elements.html#the-select-element),
[§4.10.18](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#form-control-infrastructure),
[§4.10.21](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#constraints)
and [§4.16.3](https://html.spec.whatwg.org/multipage/semantics-other.html#pseudo-classes),
and the WHATWG URL Living Standard
[§4.3](https://url.spec.whatwg.org/#url-writing), consulted on 1 January 2027.
