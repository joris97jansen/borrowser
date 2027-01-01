use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use addressing::BrowserUrl;
use gfx::input::to_input_id;
use html::internal::{
    ControlValidity, ControlValue, FormElementKind, FormGroup, Id, ValidityInput,
};

use super::FormControlIndex;
use crate::input_state::DocumentInputState;

/// A projection of one committed tree and its current native input state.
#[derive(Default)]
pub(super) struct DocumentValidity {
    controls: HashMap<Id, ControlValidity>,
    forms: HashMap<Id, Vec<Id>>,
    fieldsets: HashMap<Id, bool>,
}

impl DocumentValidity {
    pub(super) fn take_invalid_controls(&mut self, form: Id) -> Vec<Id> {
        self.forms.remove(&form).unwrap_or_default()
    }

    pub(super) fn selector_validity(&self, node: Id) -> Option<bool> {
        if let Some(control) = self.controls.get(&node) {
            return control.is_valid();
        }
        self.forms
            .get(&node)
            .map(Vec::is_empty)
            .or_else(|| self.fieldsets.get(&node).copied())
    }
}

impl FormControlIndex {
    pub(super) fn evaluate_validity(&self, input: &DocumentInputState) -> DocumentValidity {
        let mut validity = DocumentValidity::default();
        for element in self
            .elements
            .iter()
            .filter(|element| element.kind == FormElementKind::Form)
        {
            validity.forms.insert(element.node, Vec::new());
        }

        let store = &input.input_values;
        let radio_states = self.radio.validation_states(store);
        let selects_with_selection: HashSet<_> = self
            .controls
            .iter()
            .filter_map(|control| {
                let ControlValue::Option {
                    select: Some(select),
                    selected,
                    validation_placeholder: false,
                    ..
                } = control.value
                else {
                    return None;
                };
                input
                    .option_selected(control.node, Some(select), selected)
                    .then_some(select)
            })
            .collect();

        for control in self.controls.iter() {
            let id = control.node;
            let value = match control.value {
                ControlValue::Editable { .. } => ValidityInput::Editable {
                    value: store.get(id).unwrap_or_default(),
                    user_edited: store.inner().is_value_user_edited(to_input_id(id)),
                },
                ControlValue::DefaultOn { .. } => {
                    let (group_required, checked) = self.radio.group_for(id).map_or_else(
                        || (false, store.is_checked(id)),
                        |group| radio_states[group],
                    );
                    ValidityInput::Checkable {
                        checked,
                        group_required,
                    }
                }
                ControlValue::Select { .. } => ValidityInput::Select {
                    has_non_placeholder_selection: selects_with_selection.contains(&id),
                },
                _ => ValidityInput::Other,
            };
            let state = control.validate(value, BrowserUrl::is_valid_absolute);
            validity.controls.insert(id, state);
            if state.is_valid() == Some(false) {
                if let Some(invalid) = self.by_id[&id]
                    .owner
                    .and_then(|owner| validity.forms.get_mut(&owner))
                {
                    invalid.push(id);
                }
                if let Some(fieldset) = control.fieldset {
                    validity.fieldsets.insert(fieldset, false);
                }
            }
        }

        // A fieldset summarizes DOM descendants independently of form ownership.
        // Walk from inner to outer so each invalid branch propagates once.
        for group in self.grouping.entries.iter().rev() {
            if let FormGroup::Fieldset {
                node,
                parent_fieldset,
                ..
            } = *group
            {
                let valid = *validity.fieldsets.entry(node).or_insert(true);
                if !valid && let Some(parent) = parent_fieldset {
                    validity.fieldsets.insert(parent, false);
                }
            }
        }
        validity
    }

    pub(crate) fn validity_debug_snapshot(
        &self,
        input: &DocumentInputState,
        max_rows: usize,
    ) -> String {
        let validity = self.evaluate_validity(input);
        let total = validity.controls.len() + validity.forms.len() + validity.fieldsets.len();
        let mut snapshot = format!("FormValidity {{ total={total}\n");
        let mut rows = 0;
        for element in self.elements.iter() {
            if rows == max_rows {
                break;
            }
            let node = element.node;
            let write_row = if let Some(state) = validity.controls.get(&node) {
                writeln!(snapshot, "    node={} control={state:?}", node.0)
            } else if let Some(invalid) = validity.forms.get(&node) {
                writeln!(
                    snapshot,
                    "    node={} form_valid={} invalid_controls={}",
                    node.0,
                    invalid.is_empty(),
                    invalid.len()
                )
            } else if let Some(valid) = validity.fieldsets.get(&node) {
                writeln!(snapshot, "    node={} fieldset_valid={valid}", node.0)
            } else {
                continue;
            };
            write_row.expect("writing to String");
            rows += 1;
        }
        if total > rows {
            writeln!(snapshot, "    omitted={}", total - rows).expect("writing to String");
        }
        snapshot.push('}');
        snapshot
    }
}
