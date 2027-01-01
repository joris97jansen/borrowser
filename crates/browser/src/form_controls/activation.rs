use std::collections::HashMap;

use gfx::input::to_input_id;
use html::internal::{ButtonKind, ControlKind, ControlValue, Id, InputKind};
use layout::HitKind;

use super::FormControlIndex;
use crate::input_state::DocumentInputState;

/// Result of applying native activation to the current document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlActivation {
    NoChange,
    StateChanged,
    Submit { form: Id, submitter: Id },
}

impl ControlActivation {
    fn state_change(changed: bool) -> Self {
        if changed {
            Self::StateChanged
        } else {
            Self::NoChange
        }
    }
}

impl FormControlIndex {
    pub(crate) fn activate(&self, input: &mut DocumentInputState, id: Id) -> ControlActivation {
        let Some(control) = self.control(id).filter(|control| !control.disabled) else {
            return ControlActivation::NoChange;
        };

        match control.kind {
            ControlKind::Input(InputKind::Checkbox | InputKind::Radio) => {
                let kind = if control.kind == ControlKind::Input(InputKind::Checkbox) {
                    HitKind::Checkbox
                } else {
                    HitKind::Radio
                };
                let changed = self
                    .activate_checkable(input.input_values.inner_mut(), id, kind)
                    .unwrap_or(false);
                ControlActivation::state_change(changed)
            }
            ControlKind::Option => {
                let ControlValue::Option {
                    select: Some(select),
                    selected,
                    ..
                } = control.value
                else {
                    return ControlActivation::NoChange;
                };
                let Some(parent) = self.control(select) else {
                    return ControlActivation::NoChange;
                };
                if parent.disabled
                    || !matches!(parent.value, ControlValue::Select { multiple: false })
                {
                    return ControlActivation::NoChange;
                }
                let previous = input.option_picks.insert(select, id);
                ControlActivation::state_change(
                    previous.map_or(!selected, |previous| previous != id),
                )
            }
            ControlKind::Button(kind) | ControlKind::Input(InputKind::Button(kind)) => {
                let Some(form) = self.by_id[&id].owner else {
                    return ControlActivation::NoChange;
                };
                match kind {
                    ButtonKind::Submit => ControlActivation::Submit {
                        form,
                        submitter: id,
                    },
                    ButtonKind::Reset => {
                        ControlActivation::state_change(self.reset_form(input, form))
                    }
                    ButtonKind::Button => ControlActivation::NoChange,
                }
            }
            _ => ControlActivation::NoChange,
        }
    }

    fn reset_form(&self, input: &mut DocumentInputState, form: Id) -> bool {
        let store = input.input_values.inner_mut();
        let mut changed = false;
        for element in self
            .elements
            .iter()
            .filter(|element| element.ownership.owner() == Some(form))
        {
            let id = element.node;
            let Some(control) = self.control(id) else {
                continue;
            };
            match control.value {
                ControlValue::Editable { .. } => {
                    if let Some(default) = control.initial_editable_value() {
                        let input_id = to_input_id(id);
                        // Reset can clear a length failure even if the current
                        // text already equals its authored default.
                        changed |= store.is_value_user_edited(input_id);
                        if store.reset_value(input_id, &default) {
                            input.interaction.text_edit_applied(id);
                            changed = true;
                        }
                    }
                }
                ControlValue::DefaultOn {
                    default_checked, ..
                } => {
                    let checked = self.radio.default_checked(id, default_checked);
                    changed |= store.reset_checked(to_input_id(id), checked);
                }
                ControlValue::Select { .. } => {
                    if let Some(option) = input.option_picks.remove(&id) {
                        changed |= !self.control(option).is_some_and(|control| {
                            matches!(control.value, ControlValue::Option { selected: true, .. })
                        });
                    }
                }
                _ => {}
            }
        }
        changed
    }

    pub(crate) fn reconcile_option_picks(&self, picks: &mut HashMap<Id, Id>) {
        picks.retain(|select, option| {
            self.control(*select).is_some_and(|control| {
                matches!(control.value, ControlValue::Select { multiple: false })
            }) && self.control(*option).is_some_and(|control| {
                matches!(control.value, ControlValue::Option { select: Some(owner), .. } if owner == *select)
            })
        });
    }
}
