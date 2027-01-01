# AR6 form labels and fieldsets

[AR6 (#1222)](https://github.com/joris97jansen/borrowser/issues/1222) extends
[form ownership](ar2-form-ownership.md), [typed controls](ar3-form-control-state.md)
and [native activation](ar5-native-control-activation.md).

## Labels

HTML resolves association in the committed ordinary tree. An explicit `for`
matches the first element in tree order with that exact nonempty ID. A missing
or empty target, or a first match that is non-labelable, leaves the label
unassociated. An explicit reference takes precedence over descendant lookup.
Without `for`, the first labelable descendant supplies the association, even
when malformed markup contains several candidates. The built-in labelable
elements are buttons, non-hidden inputs, meter, output, progress, select and
textarea. A labelable element may lack native activation support.

The label retains its source node identity. Consumers can read its descendant
text on demand with HTML ASCII whitespace collapsed and script text skipped.
This DOM caption is available as input to future accessibility work. Accessible
name calculation and platform accessibility APIs are deferred.

Layout hit testing reports the source node of inline text. GFX routes a
matched pointer press and release on a label or its eligible content to
Browser. The HTML association and interactive-content rules let directly hit
controls and linked descendants keep their own actions. Browser forwards the
label command through the existing activation path, including radio grouping,
disabled checks and retained paint invalidation. Forwarding covers existing
checkbox, radio and form button actions. Label pointer forwarding requires a
resolved hit source. Descendant hit testing inside opaque inline blocks,
label-driven focus transfer and additional widgets are deferred.
DOM publication retires pressed labels and committed command targets.

## Fieldsets and legends

Each fieldset has an optional nearest enclosing fieldset and an optional
caption given by its first direct HTML `legend` child. The caption need
not precede other content. Each direct legend records its fieldset. Later
direct legends do not act as the group's caption or exempt their contents.
A legend wrapped in another element does not establish a fieldset relationship.

For input, button, select and textarea, disabledness includes the control's
own attribute and every applicable disabled ancestor fieldset. A fieldset's
first legend subtree removes only that fieldset's contribution. An outer
fieldset can still disable controls in an inner first legend, and an inner
disabled fieldset can disable controls inside an outer first legend.
Grouping and disabledness follow DOM ancestry even if `form` names a
different owner. Options retain their own disabled and optgroup rules.
Option activation also requires the owning select to be enabled.

The browser uses the effective flag for text focus, user editing, control
activation, and admission of a submit button's typed intent. Focus navigation,
validation and entry construction can consume this same control fact as those
features land. Fieldset box presentation, dynamic CSS state selectors and
actual form submission have separate scope.

These rules follow the WHATWG HTML Living Standard §§ 3.2.5.2.7, 4.10.2,
4.10.4, 4.10.15, 4.10.16 and 4.10.19.5 as read on 1 January 2027.
[Interactive content](https://html.spec.whatwg.org/multipage/dom.html#interactive-content)
[Labels](https://html.spec.whatwg.org/multipage/forms.html#the-label-element)
[Fieldsets and legends](https://html.spec.whatwg.org/multipage/form-elements.html#the-fieldset-element)
[Disabled controls](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#enabling-and-disabling-form-controls:-the-disabled-attribute)

## Diagnostics

`Tab::form_grouping_debug_snapshot(max_rows)` reports label association or
failure, fieldset nesting, the first legend, and authored and inherited
fieldset disabledness, in tree order. `Tab::form_control_state_debug_snapshot`
shows each control's effective disabledness and enclosing fieldset when
present. The snapshots use document-local node IDs and omit authored
captions, IDs, names and values. They are internal regression formats.
