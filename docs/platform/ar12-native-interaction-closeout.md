# AR12 forms, inputs, focus, and native interaction closeout

[Milestone AR](https://github.com/joris97jansen/borrowser/milestone/104) is
complete for native HTML interaction in the no-JavaScript static renderer.
Within one committed document, supported controls have live state, react to
native commands, participate in focus and validation, and can submit a scoped
GET to the current tab.
[AR12 (#1228)](https://github.com/joris97jansen/borrowser/issues/1228) ties
those behaviors and their evidence to the
[AR1 ownership contract](ar1-forms-inputs-focus-native-interaction-contract.md)
and the [remaining gaps](../engine-feature-gap-tracker.md#ar12-native-interaction-closeout-1228).

## Forms and live control state

- **Ownership.** HTML discovers form-related elements in ordinary tree order,
  including HTML descendants at foreign integration points. Template contents
  are inert. Direct ownership covers `input`, `button`, `select`, `textarea`,
  `fieldset`, and `output`. An explicit `form` uses the first exact ID match
  in the tree. Empty references, missing IDs, and first matches of the wrong
  kind leave the control unowned. With no explicit reference, the nearest
  HTML form ancestor owns it. External controls keep their position in
  document order. [AR2 ownership](ar2-form-ownership.md)
- **State.** HTML derives typed defaults from the committed DOM. Browser's
  document input state preserves compatible live edits and checkedness across
  publications. Text-like inputs and textarea have sanitized current values
  and independent dirty-value flags. Number has initialized value state.
  Hidden inputs and buttons have reflected values. Checkboxes and radios
  track live checkedness. Select state includes option associations, values,
  default and live selectedness, and multiple selections initialized from
  markup. Readonly and effective disabledness constrain applicable actions.
  Commands tied to an earlier DOM revision expire on publication.
  [AR3 typed state](ar3-form-control-state.md)
- **Editing.** Native insertion and deletion operate on enabled, mutable
  text, search, tel, URL, email, password, and textarea controls. Caret
  offsets use UTF-8 scalar boundaries. Textarea keeps normalized line
  breaks, and password presentation masks the live value. Readonly text can
  receive focus and caret movement. The scoped editor enforces a text
  growth budget. [AR4 text editing](ar4-native-text-editing.md)
- **Activation and reset.** Pointer release and focused checkbox or radio
  Space input use native activation. Checkboxes toggle, and radios clear
  checked peers with the same resolved owner and exact nonempty name.
  An internal option command picks an enabled option in an enabled single
  select. Enabled owned submitters start a typed submission attempt. Reset
  restores supported owned controls to their committed defaults and clears
  their edit state. Plain buttons have no AR form action.
  [AR5 activation](ar5-native-control-activation.md)
- **Labels and grouping.** An explicit `for` associates a label only when the
  first exact ID match is labelable. Without `for`, the first labelable
  descendant supplies the association. Eligible pointer hits can forward
  checkbox, radio, and form button activation. A disabled fieldset disables
  applicable descendants except within its first direct legend subtree.
  Other disabled ancestors still apply. The first direct legend also
  supplies the group's caption.
  [AR6 labels and fieldsets](ar6-form-labels-and-fieldsets.md)

## Focus and retained rendering

Browser owns the active element and one sequential focus scope. Eligible
controls, anchors with `href`, and HTML elements opted in by `tabindex`
participate. Effective disabledness, inertness, and computed display can
exclude candidates. Tab and Shift+Tab traverse positive indices first in
ascending order with tree-order ties, then zero and default stops in tree
order. Negative indices allow direct focus and stay out of sequential
order. The order wraps within the document. Autofocus picks the first
eligible marked element once after parsing and stylesheet settlement on a
screen frame, subject to prior focus transitions.
[AR7 focus](ar7-native-document-focus.md)

CSS matches live facts supplied by Browser. The supported selectors include
`:checked`, `:enabled`, `:disabled`, `:focus`, `:required`, `:optional`,
`:read-write`, `:read-only`, `:placeholder-shown`, `:valid`, and
`:invalid`. For example, toggling a checkbox off clears `:checked` while
its authored `checked` attribute can still match `[checked]`.
[AR8 selector and rendering contract](ar8-native-state-selectors-and-control-rendering.md)
and [Selectors Level 4 §§9.3 and 12, January 2026](https://www.w3.org/TR/2026/WD-selectors-4-20260122/#input-pseudos)

Browser queues retained viewport Paint for changed native presentation and
dirties Style before retained reuse when active selectors depend on native
state. The live restyle is document-wide, and CSS evaluates the cascade and
classifies computed-style impact. Layout owns control geometry, including
the scoped single-line select face, and can be reused when the resulting
geometry inputs are compatible. Paint consumes geometry, computed style,
and live visuals to draw values, checkedness, selected captions, scoped
disabled and readonly faces, and screen focus rings. A pointer or key
change routed after Paint is reflected in the follow-up frame.
[AR8 rendering](ar8-native-state-selectors-and-control-rendering.md#layout-and-paint)
and [AC retained runtime](../rendering/ac10-retained-rendering-runtime-closeout.md)

## Validation, form data, and submission

HTML evaluates required values and checkedness or selectedness, email and
scoped absolute URL syntax, user-edited UTF-16 lengths, and number bounds
for applicable controls. It classifies barred and unsupported controls.
Form validity follows resolved ownership. Fieldset validity follows
descendants. CSS and native submission use that same evaluation. An invalid
owned control can block submission before action resolution. Form
`novalidate` and submitter `formnovalidate` bypass the check without altering
the underlying validity. [AR9 validity](ar9-constraint-validation.md)

HTML builds bounded, ordered entries from successful owned controls,
including external controls. It preserves repeated names and empty values.
Enabled readonly fields can contribute. Disabled and unnamed controls,
unchecked toggles, and non-submitter buttons are omitted. Each selected,
enabled option contributes in option order at its select's position.
Browser applies effective form settings and submitter overrides using the
document's addressing context. AH resolves the action. UTF-8 URL encoding
replaces the action query for GET and prepares a typed body for supported
POST. [AR10 data and request preparation](ar10-native-form-submission.md)

Browser hands eligible same-tab HTTP(S) GET requests to the AJ loader
through AI Fetch with `FormAction` purpose. A destination with a fragment
that otherwise matches the active URL preserves the document without
fetching. Rejected preparation, queue failure, and pre-admission load
failures preserve the active document.
An eligible replacement starts a new retained identity domain and seeds
input state from the new DOM. After response admission, later failures
follow AJ's admitted-document behavior. URL-encoded POST preparation
produces `PostDeferred` at handoff.
[AR11 loading and response outcomes](ar11-native-form-loading.md)

The HTML Living Standard (1 January 2027) defines the reference algorithms
for [association §4.10.18.3](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#association-of-controls-and-forms),
[focus §6.6](https://html.spec.whatwg.org/multipage/interaction.html#focus),
[constraints §4.10.21](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#constraints),
and [submission and entry construction §§4.10.22.3–7](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#form-submission-algorithm).
The AR contracts specify Borrowser's implemented subsets.

## AG interaction evidence

`make conformance-interaction` runs two Borrowser-only AG fixtures with
production Tab commands, parsing, and retained frames. They compare internal
snapshots of commands, control and focus transitions, dirty state, planned
and executed frame work, submission handoff, and replacement. Ownership,
grouping, validity, and control presentation also have bounded internal
debug observations in their respective contracts. Authored values and
submission payloads are redacted in engine diagnostics.

| Fixture | Observations |
| --- | --- |
| [`interaction/controls`](../../crates/conformance/fixtures/interaction/controls/page.fixture.json) | Sequential focus, text entry, checkbox toggle, radio peer changes, single-select option picking, and retained Style, Layout, and Paint decisions. [Snapshot](../../crates/conformance/fixtures/interaction/controls/page.interaction.snap) |
| [`interaction/submission`](../../crates/conformance/fixtures/interaction/submission/page.fixture.json) | Required-field rejection, focus and editing with retained Style and Layout, encoded GET and initiator metadata, and replacement from supplied HTML with fresh control and focus state and an advanced identity domain. [Snapshot](../../crates/conformance/fixtures/interaction/submission/page.interaction.snap) |

The fixtures supply the response locally. Browser's separate
[loopback regression](../../crates/browser/src/tab/tests/form_submission.rs)
exercises pointer activation, HTTP, and the runtime parser. The interaction
snapshots have no Chromium or AWS comparison path.

## Remaining gaps and extension points

The [feature gap tracker](../engine-feature-gap-tracker.md#ar12-native-interaction-closeout-1228)
records the remaining forms, editing, platform input, accessibility, runtime,
and navigation scope.

- [AS accessibility](https://github.com/joris97jansen/borrowser/milestone/105)
  can project HTML labels, legend captions, control semantics, validity,
  active focus, and rendered geometry into accessibility state. Accessible
  name calculation and platform delivery belong to that projection.
- [AT cache, cookies, storage, and networking](https://github.com/joris97jansen/borrowser/milestone/106)
  can extend Fetch admission and storage policy using typed method,
  initiator, and top-level storage context. AT6 already applies the default
  GET cache policy and sets no-store on prepared POST intents.
  [AT6 cache integration](at6-fetch-cache-integration.md)
- [AU compatibility and quirks](https://github.com/joris97jansen/borrowser/milestone/107)
  can use scoped real-world fixtures to qualify ownership, focus order,
  default rendering, and form behavior.
- A future navigation and history milestone can extend typed submission
  handoff with target selection, redirects, and history policy at the
  Browser and AJ boundary.
- A future JavaScript and runtime milestone, if reopened, can expose
  scriptable controls and define event sequencing around existing HTML
  state transitions and Browser commands.
- A future editing and selection milestone can build on document focus,
  value revisions, and caret state, adding selection, IME, and document
  editing semantics at the input boundary.
