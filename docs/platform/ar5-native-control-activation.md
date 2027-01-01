# AR5 native control activation

[AR5 (#1221)](https://github.com/joris97jansen/borrowser/issues/1221) applies
native commands to the [typed controls](ar3-form-control-state.md) in one
committed document. It uses [resolved form ownership](ar2-form-ownership.md)
and the existing [text editing state](ar4-native-text-editing.md).

- Checkboxes toggle live checkedness. Radios check the target and clear any
  checked peer in the same form owner and exact, nonempty name group. Radios
  with no owner can share a group. Activation requires an enabled target
  and clears all checked peers, including disabled ones.
  A surviving radio keeps this live checkedness across publications when
  its own authored checkedness is unchanged.
- An option command picks an enabled option in its enabled single select.
  The live pick supersedes the committed tree's initial selectedness for
  that select. It survives publication while both nodes remain associated
  and the select stays single. Retiring the association drops the pick.
- An owned submit button returns a typed result with the form and submitter.
  An owned reset button resets the form. Ordinary buttons, unowned buttons,
  unsupported input types and disabled controls have no activation effect.
  For an ordinary HTML button, missing and invalid type keywords default to
  submit. An auto button with command attributes has no native form
  action. A button belonging to a customizable select is inert in this
  subset.
- Reset uses the current committed defaults for supported owned controls,
  including controls associated through `form` and disabled or readonly
  members. It restores sanitized input and textarea values, clears dirty
  value and checkedness, resolves radio defaults to the last authored
  checked member, and restores the select's initial selectedness algorithm.
  It leaves attributes and child text intact.

These transitions follow the WHATWG HTML Living Standard §§ 4.10.5, 4.10.6,
4.10.7 and 4.10.23 for [input activation](https://html.spec.whatwg.org/multipage/input.html#the-input-element),
[button and option behavior](https://html.spec.whatwg.org/multipage/form-elements.html),
and [form reset](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#resetting-a-form).
They cover the ordinary committed document tree and the AR2 ownership subset.

GFX routes pointer release and focused checkbox and radio Space input.
Browser authorizes the target and applies control state. Option picking
uses the internal `Tab` activation command. Command targets expire at the
next DOM publication or document replacement. Changes request retained
viewport paint and frame work using `InputStateChanged`. The control state
snapshot reads current checkedness and selectedness without exposing
authored names or values.

Label activation and fieldset disabledness are described in [AR6](ar6-form-labels-and-fieldsets.md).
Multiple-select interaction, select picker presentation, customizable selects,
command and popover actions,
sequential focus, dynamic CSS state selectors, validation, form submission
and DOM events are deferred. The submit result performs no network or
navigation work.
