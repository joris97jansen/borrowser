# AR1 forms, inputs, focus and native HTML interaction

## 1. Scope and production baseline

[AR1 (#1217)](https://github.com/joris97jansen/borrowser/issues/1217) defines
the architecture for [Milestone AR](https://github.com/joris97jansen/borrowser/milestone/104).
It changes documentation only. The production baseline is commit
`3c9de3a802670a1f902ac22f1396e9430a12ec87`, tree
`435e7cf4df008c78d3aef3629b475ddac35d062a`.

At this baseline, the parser builds form and select trees. Browser seeds a
subset of controls. GFX routes input, supports some editing and toggles, and
draws control state. The engine can discover an authored form action. These
capabilities leave gaps in association, focus navigation, validation, dynamic
styling and submission.

The **AR contract** below describes how native keyboard and pointer commands
should work without JavaScript or DOM event dispatch. Examples give expected
semantics for later work. **Baseline** observations describe existing behavior.
The linked standards identify the relevant algorithms. Live upstream text was
unavailable for this review. The [AE9a](../html5/ae9-form-tree-construction-contract.md)
and [AE9b](../html5/ae9b-current-select-tree-construction-contract.md) HTML pin
`88ae68cb961651f0f92c5d2046049f53ecdfc6cf` covers parser acceptance only.

## 2. Terminology

| Term | Meaning in the AR contract |
| --- | --- |
| Form element | An HTML `form` that can own controls and supply submission settings. |
| Form-associated element | An element in the HTML category that can have a form owner. Listed, submittable and labelable are distinct categories with different algorithms. |
| Form owner | The associated form element, or null. A control can belong to a form outside its ancestor chain. |
| Control default value | The type-specific starting or reset value derived from markup, such as a text input's `value` attribute or a textarea's child text. |
| Control current value | The live value after initialization and any applicable edits, normalization or reset. It can differ from the default. |
| Checkedness | The live on/off state of a checkbox or radio. The `checked` attribute supplies default checkedness. |
| Selectedness | Whether an option is currently selected. The `selected` attribute expresses default selection. |
| Disabled state | Effective disabledness under HTML rules, including applicable inheritance. It restricts interaction, validation and entry eligibility. |
| Readonly state | An editing restriction on applicable controls. It has separate consequences for focus, validation and entry construction. |
| Dirty value flag | HTML state governing whether changes to the default still update the live value where applicable. Dirty checkedness and option dirtiness are separate. |
| Focused element | The element corresponding to current document focus in the supported model. A pressed target or a candidate for sequential navigation need not be focused. |
| Successful control | Shorthand for a control contributing data for this form and submitter under the entry-list algorithm. Success here says nothing about validity or delivery. |
| Form data entry | One ordered name/value pair. A control can contribute zero, one or several entries, and names may repeat. |
| Submission request | Typed intent carrying the effective target, method, encoding and applicable data. Execution requires independent admission. |

## 3. Ownership and dependency boundaries

| Owner | Inputs and authority | Output and boundary |
| --- | --- | --- |
| HTML/DOM | Interprets the committed tree, control attributes and relevant live facts. Defines association, labels, initial state, constraints, validation rules and successful controls. | Supplies semantic facts, ordered entries and effective submission settings. Tree construction never edits live values. |
| Controls/UI | Applies HTML rules and accepted commands to live values, checkedness, selectedness and control-specific activation state. | Produces mutations and deterministic control diagnostics. It cannot select another document or issue requests. |
| Browser/runtime | Owns document interaction lifetime, active and focused targets, native command dispatch, focus navigation, submission coordination, retained invalidation and debug coordination. | Routes facts and schedules work. It cannot repair the parser tree or decide CSS matching. |
| CSS | Consumes DOM and authoritative state facts. Owns supported pseudo-classes, cascade, computed style, dependency classification and style impact. | Supplies style and invalidation decisions. Matching must never change controls. |
| Layout | Consumes computed style and control presentation inputs. Owns control boxes, intrinsic sizing, used geometry and hit information. | Supplies geometry. A box cannot establish form membership or focus order. |
| Paint | Consumes layout, visual style and current visual state. | Owns control primitives, supported focus rings and visual output. Drawing cannot activate a control. |
| AH addressing | Resolves references against an explicit base and supplies typed URLs, origin facts, resource addresses and retrieval identity. | Resolution grants no permission to dispatch. |
| AI Fetch / Networking | Admits typed requests and routes, executes supported transport, handles redirects and reports responses or failures. | Receives effective request data. It cannot determine HTML submission semantics. |
| AJ document loading with Browser | Correlates admitted work with document lifetime and evaluates response eligibility. | Coordinates cancellation, activation, parsing and publication. A handoff alone cannot replace a document. |

[AE14](../html5/ae14-html-parser-foundation-closeout.md#forms-and-select) places
runtime behavior outside tree construction. AE9b's broad reference to future
Browser/runtime work describes that parser boundary. Within it, HTML defines
what initial state means, Browser decides when to initialize or reconcile it,
and Controls/UI maintains the live state. Layout and Paint retain their own
rendering responsibilities.

Controls/UI is a logical responsibility. The existing
[input subsystem](../architecture/ARCHITECTURE.md) divides work
between dependency-free [input_core](../../crates/input_core/Cargo.toml),
[GFX](../../crates/gfx/Cargo.toml) and [Browser](../../crates/browser/Cargo.toml).
GFX currently handles routing, toolkit focus policy and caret placement.
Browser owns the lifetime of those objects. Document focus authority under
AR remains with Browser even when the host toolkit tracks focus. Preserve
the [HTML crate's](../../crates/html/Cargo.toml) independence from UI.

## 4. Document initialization and live state

[AR2](ar2-form-ownership.md) defines the implemented discovery and ownership
subset for the committed tree and the remaining parser-association gap.

**Baseline.** The [tree builder](../../crates/html/src/html5/tree_builder/dispatch/form_controls.rs#L25-L49)
maintains a form pointer for parsing and recovery. Browser
[commits the DOM and address state](../../crates/browser/src/tab/events.rs#L439-L456)
before [seeding controls](../../crates/browser/src/form_controls/seed.rs).
It seeds text inputs, textareas, checkboxes and radios, preserving existing
values where supported. The [radio index](../../crates/browser/src/form_controls/index.rs)
uses groups derived from ancestor form or document scope and trimmed names.
This approximation cannot resolve general form ownership.

**AR contract.** Traverse ordinary children in tree order. Check each element's
namespace. A foreign element named `input` is ineligible, but traversal through
foreign content can reach eligible HTML descendants at
[integration points](../html5/ae14-html-parser-foundation-closeout.md#templates-and-foreign-content).
Keep template contents inert. Use the parser-created textarea text after the
parser has suppressed one initial LF where required. Runtime newline
normalization must preserve any remaining leading LF.

Apply HTML [categories](https://html.spec.whatwg.org/multipage/forms.html#categories)
and [association of controls and forms](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#association-of-controls-and-forms),
including the rules for resetting the form owner. For an eligible explicit
`form` reference, the first element in the same tree with the matching ID
must be a form. An earlier non-form with that ID prevents using a later form.

```html
<form id=f><input form=missing name=x></form>
<input form=f name=y>
```

With no `missing` ID, `x` has a null owner even inside `f`. There is no
ancestor fallback. The external `y` belongs to `f`. Without an explicit
reference, account for HTML's ancestor and parser-specific association rules.
Neither final ancestry nor the parser pointer alone proves ownership.
[Radio groups](https://html.spec.whatwg.org/multipage/input.html#radio-button-state-(type=radio))
require radios in the same tree with equal nonempty names and the same form
owner, including the case where both are unowned.

Derive defaults and live initialization according to the
[input type](https://html.spec.whatwg.org/multipage/input.html#the-input-element),
[textarea](https://html.spec.whatwg.org/multipage/form-elements.html#the-textarea-element)
or [option](https://html.spec.whatwg.org/multipage/form-elements.html#the-option-element)
rules. Preserve a compatible user edit across publication. For example, an
edited text value can remain dirty even if the user types the default again.
Neither store presence nor the [text revision](../../crates/input_core/src/state.rs#L9-L33)
implements that flag.

Respect [document and node identities](../html5/node-identity-contract.md#identity-domains).
`DomHandle` identifies the document stream, `DomVersion` orders updates and
`PatchKey` identifies nodes in that stream. Materialized `html::internal::Id`
and the [input ID bridge](../../crates/gfx/src/input/store.rs#L278-L291)
require current document provenance and representable conversions. The reverse
bridge narrows to `u32`. Equal numbers across documents prove no continuity.

Browser must reconcile surviving controls, retire disconnected or incompatible
state and reject stale commands before mutation. The existing
[DocumentInputState](../../crates/browser/src/input_state.rs) survives pending,
nonreplacing and same-document navigation. [Eligible replacement](../../crates/browser/src/tab/state.rs#L433-L441)
clears it. Reseeding alone provides no general reassociation or stale-target
guarantee.

## 5. Focus, activation and validation

**Baseline.** GFX bridges [pointer focus](../../crates/gfx/src/input/route/focus.rs)
to the toolkit and handles [keyboard input](../../crates/gfx/src/input/route/keyboard.rs)
and [release actions](../../crates/gfx/src/input/route/actions.rs#L22-L91).
Button release clears focus and requests repaint without submitting.

**AR contract.** Browser interprets a native command against the active
document. A hit identifies a candidate. Browser resolves the eligible target,
updates document focus or the active press as appropriate and dispatches the
command. Controls/UI applies the applicable edit, checkbox toggle, radio group
transition, option selection or button activation. Releasing a press away from
its target can end the press without activation. Drawing a pressed button can
never initiate submission.

Use HTML [focus](https://html.spec.whatwg.org/multipage/interaction.html#focus)
rules to distinguish focusable areas, sequential candidates and click focus.
Within a supported ordinary scope, positive `tabindex` values sort first in
ascending order with tree-order ties. Eligible zero and default candidates
follow in tree order. A negative value normally omits a target from sequential
navigation while allowing other focus paths. It does not disable the control.
Respect user-agent preferences and scope boundaries. Paint order cannot
determine traversal.

For [labels](https://html.spec.whatwg.org/multipage/forms.html#the-label-element),
explicit `for` requires the first matching ID in the tree to identify a
labelable element. `<label for=missing><input></label>` has no labeled control
when that ID is absent. Omitting `for` selects the first labelable descendant.
Apply the relevant label activation rules without assuming every label click
moves focus.

An input in a [disabled fieldset](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#enabling-and-disabling-form-controls:-the-disabled-attribute)
inherits disabledness except within that fieldset's first `legend` element
child. That exception removes only this fieldset's contribution. An otherwise
enabled, named [readonly text input](https://html.spec.whatwg.org/multipage/input.html#attr-input-readonly)
can receive focus and contribute data. It resists user edits and is barred
from constraint validation.

The [AR9 implementation](ar9-constraint-validation.md) follows HTML's rules for
[constraint applicability and validity](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#constraints).
HTML evaluates the control type, metadata and current state supplied by Browser.
Browser coordinates the applicable validation step. For example, an enabled, empty
`<input name=x required>` can block normal submission even though it would
contribute an empty value when constructing entries. Distinguish invalidity
from being barred from validation and from an unsupported constraint.

## 6. Form data and submission

[AR10](ar10-native-form-submission.md) implements ordered entries and typed
GET and URL-encoded POST preparation through native submitter activation.
The AR10 contract describes request limits, rejections and the boundary with
AR11 loading.

**AR contract.** For a native submit command, Browser identifies the form and
eligible submitter. Apply HTML's [submission algorithm](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#form-submission-algorithm),
including applicable submitter overrides and validation bypass rules. If
required validation fails, stop before handoff.

HTML [constructs the entry list](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#constructing-the-entry-list)
from owned submittable elements in tree order, including external controls.
Apply name and type rules. Omit disabled controls and unchecked checkboxes
or radios. Include each selected, non-disabled option of an eligible select.
Among submit buttons, only the submitter can contribute. Preserve order and
repeated names.

For one form with the following controls in order and the second button as
submitter, the entries are `[(x,A), (x,C), (s,two)]`.

```html
<form>
  <input name=x value=A>
  <input type=checkbox name=x value=B>
  <input name=x value=C readonly>
  <button type=submit name=s value=one>One</button>
  <button type=submit name=s value=two>Two</button>
</form>
```

The unchecked checkbox and first button contribute nothing. A name-keyed
map would lose one of the text values. The effective action, method and
encoding can come from the submitter. Browser coordinates AH resolution
using the document context and HTML's action rules, then hands off the
appropriately encoded intent only when supported. Constructing entries or
a request issues no I/O by itself.

**Baseline and admission boundaries**

1. [AH7 discovery](ah7-html-resource-reference-discovery.md#supported-reference-matrix)
   records an [authored action](../../crates/browser/src/page/html_resources.rs#L71-L103)
   only when the attribute is present. An exactly empty value uses the complete
   document URL. Nonempty values, including whitespace, go through the active
   base resolver. A missing record does not rule out submission to the
   document URL. Discovery cannot
   apply `formaction`, choose a method or authorize loading. Browser supplies
   the [document URL, active base and origin](../../crates/browser/src/page/addressing.rs#L35-L64).
2. [AI Fetch](ai10-fetch-http-networking-response-handling-foundation-closeout.md#typed-requests-and-admission)
   supports bodyless GET. A `FormAction` purpose can be represented, but
   [route validation](../../crates/net/src/request.rs#L154-L186) admits no
   execution route for it. The [bus](../../crates/bus/src/lib.rs#L129) checks
   admission. Never relabel a form as a link, silently substitute GET for
   POST or bypass rejection. Networking must never traverse the DOM, select
   a submitter, reinterpret attributes, decide eligibility or construct entries.
3. [AJ loading](aj10-static-page-assembly-closeout.md) separates response
   preparation, parsing and publication. Browser correlates admitted work
   with the tab and request generation. Follow [AJ3](aj3-main-document-response-preparation.md#pending-navigation-and-active-document)
   for cancellation and replacement. Invalid targets, rejected requests and
   cancelled pending loads cannot activate a replacement or fabricate a
   successful response. Late results cannot revive retired work.

## 7. Styling, layout, paint and retained invalidation

**Baseline.** [AF4d](../css/af4d-tree-structural-pseudo-class-matching.md)
and the [selector parser](../../crates/css/src/selectors/parser/pseudo.rs#L94-L115)
support structural identifier pseudo-classes. Dynamic control and focus
pseudo-classes remain unsupported. [GFX paints before routing input](../../crates/gfx/src/viewport.rs#L374-L457).
A requested [follow-up](../../crates/browser/src/rendering/frame.rs#L233-L235)
becomes `InputStateChanged`. [Browser queues it](../../crates/browser/src/tab/state.rs#L610-L615)
and the [work plan](../../crates/browser/src/rendering/work_plan.rs#L195-L201)
merges pending and retained dirty work. This [classified request](../../crates/browser/src/rendering/invalidation.rs#L355-L364)
asks for [viewport paint](../../crates/browser/src/rendering/invalidation.rs#L591-L598)
and frame orchestration. Queuing it alone does not
establish that every interaction advances a [paint generation](../../crates/browser/src/page/retained_render_state.rs#L444-L489).

**AR contract.** Consider an initially checked checkbox. After a native
toggle off, the `checked` attribute remains present. Under Selectors Level 4,
[`[checked]`](https://drafts.csswg.org/selectors-4/#attribute-selectors)
still matches while [`:checked`](https://drafts.csswg.org/selectors-4/#input-pseudos)
ceases to match. Moving focus is a separate change. CSS decides supported
[user action pseudo-classes](https://drafts.csswg.org/selectors-4/#useraction-pseudos),
including when `:focus-visible` applies.

1. Browser supplies neutral state changes covering old and new focus targets
   and affected controls, including changed radio peers. CSS determines
   selector dependents and style impact. Preserve [AF9's ownership](../css/af9-selector-cascade-invalidation-dependencies.md#ownership-boundary)
   without fabricating attribute mutations or inspecting selectors in Browser.
2. Apply any required style invalidation **before retained style reuse**.
   [Frame preparation](../../crates/browser/src/page/style_phase.rs#L55-L67)
   ensures retained style before deriving the frame work plan. A late paint
   request cannot correct a stale style decision.
3. After any required cascade and recomputation, CSS compares computed styles
   and classifies [downstream impact](../css/ad7-css-owned-invalidation-impact-classification.md).
   Browser combines this with intrinsic and visual changes. A proven
   visual-only change can repaint. Changed intrinsic sizing requires layout
   consideration. Unknown impact requires [AC's conservative fallback](../rendering/ac10-retained-rendering-runtime-closeout.md#conservative-fallback-behavior)
   across style, layout and paint. Reuse requires compatible inputs.

[Layout's limited control classification](../../crates/layout/src/replaced_element.rs#L115-L167)
supports boxes and [intrinsic sizing](../rendering/x4-intrinsic-sizing-supported-content.md).
Layout must never derive form owners, label associations, validation,
successful controls or focus order, or mutate controls. [Paint](../../crates/gfx/src/paint/replaced.rs#L18-L145)
draws supplied checked, pressed and focused state. It must never reconstruct
HTML semantics, choose focus or change values.

## 8. Diagnostics, failure and resource boundaries

Process commands in order against current targets. Bound tree walks, group
work, entry counts, encoded buffers and diagnostic output. Check size
arithmetic and identity conversions. Preserve UTF-8 character boundaries
when editing. On exhaustion, report the failed operation without dispatching
partial data. Cancel retired work and reject stale generations.

Keep unresolved association, unsupported behavior, failed validation,
address resolution failure, admission rejection, transport failure and
cancellation distinguishable. An absent owner can be a valid outcome.
Rejection before dispatch creates no worker or network terminal event.

Controls/UI owns deterministic transition diagnostics. Browser coordinates
observations of ownership, control and focus changes, validation, ordered
entries, submission decisions and [retained work](../rendering/ac8-incremental-rendering-debug-snapshots.md).
Use stable order and observation-local identities. Distinguish planned work
from actual reuse or recomputation. Follow [AH7's privacy boundary](ah7-html-resource-reference-discovery.md#debug-integration-and-privacy).
Redact private names and values, credentials, payloads and sensitive URL
components. Reserve exact data assertions for controlled fixtures. Reading
diagnostics must never mutate state, schedule work or issue requests.
Snapshots are internal regression contracts with no public API guarantee.

## 9. Scope exclusions and extension points

Later AR work can extend HTML association and constraints, Controls/UI edits
and activation, Browser focus navigation and command handling, CSS state
matching, Layout presentations and Paint primitives. Scoped GET submission
requires explicit transport and loader support. POST remains deferred pending
separate support decisions. [AR7](ar7-native-document-focus.md) defines the
implemented focus and autofocus subset. [AR8](ar8-native-state-selectors-and-control-rendering.md)
defines the implemented selector and control presentation handoff. Future AG-compatible fixtures
can observe these transitions through Browser and compare independent
expectations. [AG5's static projections](../conformance/ag5-phase-comparison-projections.md)
alone cannot establish native interaction conformance.

AR excludes JavaScript execution, DOM event dispatch, scriptable DOM and
JavaScript form APIs, custom elements, shadow DOM form association, full
navigation and history, autofill, password managers, file picker UI, IME,
advanced editing and `contenteditable`, drag and drop, selection APIs,
accessibility platform integration, payment/request APIs and complete mobile
or native widget parity. Future scripting and event integration can enter
through document coordination while preserving HTML rules. Accessibility
can consume semantic state and geometry without deriving either from pixels.
