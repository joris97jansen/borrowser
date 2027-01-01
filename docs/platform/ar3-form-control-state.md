# AR3 typed form control state

[AR3 (#1219)](https://github.com/joris97jansen/borrowser/issues/1219) builds on
[form ownership](ar2-form-ownership.md) and the [AR1 interaction contract](ar1-forms-inputs-focus-native-interaction-contract.md).
HTML interprets the ordinary committed tree and supplies typed control records
in tree order. Browser publishes them with the ownership records. The existing
input store holds live editable text and checkedness. Its dirty value flag is
independent of both the text revision and equality with the default. The DOM
continues to hold authored attributes and text.

## Defaults and initial state

| Control | Default and current state |
| --- | --- |
| Text, search, tel, password | Preserve the authored `value` or the empty default. Remove CR and LF from the initial current value. |
| URL and single email | Apply the same newline removal, then trim HTML ASCII whitespace. |
| Multiple email | Split the default on commas, trim HTML ASCII whitespace from each token and join with commas. |
| Number | Preserve a valid floating-point spelling. Invalid spellings initialize to an empty current value. |
| Textarea | Read the direct child text after parser LF suppression. Normalize CRLF and CR in the current value and preserve any remaining leading LF. |
| Checkbox and radio | Read default checkedness from `checked` and the default/on value from `value`, using `on` for an absent attribute. Radio groups use the resolved form owner and exact nonempty name. The last authored checked radio wins on fresh initialization. |
| Hidden, submit, reset and button | Use the attribute-reflected value or the empty string. An ordinary `button` with missing or invalid `type` defaults to submit behavior. UI labels for absent submit/reset values are outside this model. |
| Select and option | Keep `multiple` on the select, plus option association, value, default selectedness and live selectedness on the options. Use the `value` attribute when present, including an explicit empty value. Otherwise derive it on demand from descendant text with HTML whitespace collapsed and script text skipped. |

For an ordinary single select, the last authored selected option wins. With
no authored selection and display size one, the first enabled option is selected.
A disabled option or an option in a disabled optgroup can be explicitly
selected. Multiple selects keep every authored selection. A single select
with a display size other than one can start without a selection, including an explicit size of zero. The select's current
values are the values of its selected options in tree order.

Input type keywords are matched ASCII case-insensitively without trimming.
Missing, empty and unrecognized keywords resolve to Text. Recognized types
outside this subset (`date`, `month`, `week`, `time`, `datetime-local`, `range`,
`color`, `file` and `image`) get an unsupported state with no live value or
state-driven widget. Layout uses the effective HTML type for its existing
text, checkbox and radio boxes. The additional editable input types have
initial values here and await their own presentation and editing support.

These rules follow the WHATWG HTML Living Standard §§ 4.10.5, 4.10.6,
4.10.7, 4.10.9, 4.10.10 and 4.10.11 for
[input states and value modes](https://html.spec.whatwg.org/multipage/input.html#the-input-element)
and [button, select, option and textarea](https://html.spec.whatwg.org/multipage/form-elements.html).
Number initialization uses the grammar in
[§ 2.3.4.3 Floating-point numbers](https://html.spec.whatwg.org/multipage/common-microsyntaxes.html#floating-point-numbers).

## Publication and diagnostics

When the committed tree is republished, a compatible dirty edit survives and
a clean value follows its new default. Control removal or a change of kind
retires the prior value and its focus, press and drag references. Eligible
replacement navigation resets document input state. Clean checkbox and radio state follows markup across publications. Store
assignments and toggles preserve live checkedness across compatible
publications. A retained checked radio takes precedence over a new default
within its group. Complete HTML checkedness transitions and reset rules
remain later work. Option selectedness
is initialized from each committed tree until option activation is introduced.

`Tab::form_control_state_debug_snapshot(max_rows)` observes current state in
committed tree order. It reports control kinds, flags, value modes, selection
and checkedness, and a count of omitted rows. The snapshot redacts nonempty
values and shows only name presence. It has no snapshot before DOM publication.
It is an internal regression format.

Disabledness covers direct attributes and option inheritance from optgroups.
Readonly and required flags apply to the relevant supported types. Disabled
fieldset propagation, native enforcement of these flags, constraint validation,
text and selection commands, reset, button activation, submission, dynamic
control styling and customizable select presentation are separate AR work.
