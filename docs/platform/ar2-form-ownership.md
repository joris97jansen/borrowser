# AR2 form element discovery and ownership

[AR2 (#1218)](https://github.com/joris97jansen/borrowser/issues/1218) implements
the committed-tree portion of the [AR1 architecture](ar1-forms-inputs-focus-native-interaction-contract.md).
The reference is the WHATWG HTML Living Standard §§ 4.10.2 and 4.10.18.3,
[Categories](https://html.spec.whatwg.org/multipage/forms.html#categories) and
[Association of controls and forms](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#association-of-controls-and-forms).
Parser recovery remains governed by the [pinned AE9a contract](../html5/ae9-form-tree-construction-contract.md).

## Active tree and listed controls

HTML discovers form-related elements on the ordinary DOM tree in preorder.
Template contents are inert. Foreign elements are ineligible for discovery,
and HTML descendants at integration points participate. Every discovered
element retains its document-local materialized node ID. Filtering the
ordered records by owner yields that form's controls in document order,
including external controls preceding their form.

`input`, `button`, `select`, `textarea`, `fieldset`, and `output` are eligible
for direct ownership in this subset. With a `form` attribute, an exact,
case-sensitive ID match selects the first element in tree order. A non-form
match, including a foreign element, blocks later matches. Empty values,
missing IDs, and non-form targets each produce an unowned control with a
distinct reason.
An explicit reference fully determines the outcome. With the attribute
absent, the nearest HTML `form` ancestor is the owner, if any.

`form`, `label`, `legend`, `option`, and `optgroup` are discovery records
without direct ownership. Indirect form exposure through a labeled control,
the parent fieldset of a legend, or the select of an option is deferred.
An explicit owner on a fieldset applies to the fieldset itself. Each child
control resolves its own owner. Fieldset disabled propagation is later AR work.
[AR3](ar3-form-control-state.md) defines select and option state. `output` has ownership coverage here and
its value and reset behavior remain deferred.

`object` and `img` are HTML form-associated elements with deferred ownership.
The obsolete `keygen` and the labelable `progress` and `meter` elements also
receive explicit unsupported records. Custom element registration and form
association are outside the no-JavaScript scope.

## Parser recovery and publication

Owner resolution uses the tree that AE actually publishes. Ignored nested
form tokens produce no form records. If recovery produces real nested form
nodes, the nearest one wins for a descendant with no explicit reference.
The [HTML parser's create-element algorithm](https://html.spec.whatwg.org/multipage/parsing.html#create-an-element-for-the-token)
can associate a control with a non-ancestor form through the form pointer.
AE publishes the recovered tree and keeps the form pointer internal. AR2
leaves pointer-only cases unowned when the recovered tree offers neither an
ancestor nor an explicit reference. A form created by the in-table recovery
path remains eligible as an explicit ID target.

Browser rebuilds the ordered records after each successful DOM publication as
part of existing input seeding. [Radio groups](https://html.spec.whatwg.org/multipage/input.html#radio-button-group)
use resolved owner identity and exact nonempty names. Two otherwise matching
radios without owners share the document's unowned group. Browser's
checked-state seeding and interaction policy consume those groups. Control
state continues in [AR3](ar3-form-control-state.md). Validation, submission
and rendering integration are later AR work.

## Diagnostic contract

`Tab::form_ownership_debug_snapshot(max_rows)` observes the committed records.
It prints node ID, element kind, and owner resolution in tree order, with a
total and an omitted count when capped. Owner IDs use the same local identity
domain as form rows. Authored IDs, form references, names, and values are
omitted. A tab without a committed DOM has no snapshot. This is an internal
regression format.

The HTML walk is iterative and bounded by the materialized tree. A nonempty
explicit reference triggers a single index of first ID targets, shared by
all explicit lookups for the publication. The index borrows attribute
strings for the walk and the retained records contain typed facts only.
