use std::cell::OnceCell;

use css::{NativeSelectorState, NativeSelectorStateProvider, selectors::NativeStatePseudoClass};
use html::internal::{ControlKind, ControlValue, Id, InputKind};

use super::{FormControlIndex, validation::DocumentValidity};
use crate::input_state::DocumentInputState;

pub(crate) struct ControlSelectorState<'a> {
    controls: &'a FormControlIndex,
    input: &'a DocumentInputState,
    validity: OnceCell<DocumentValidity>,
}

impl std::fmt::Debug for ControlSelectorState<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ControlSelectorState")
            .finish_non_exhaustive()
    }
}

impl<'a> ControlSelectorState<'a> {
    pub(crate) fn new(controls: &'a FormControlIndex, input: &'a DocumentInputState) -> Self {
        Self {
            controls,
            input,
            validity: OnceCell::new(),
        }
    }

    fn validity(&self, node: Id) -> Option<bool> {
        self.validity
            .get_or_init(|| self.controls.evaluate_validity(self.input))
            .selector_validity(node)
    }

    fn control_state(&self, node: Id) -> NativeSelectorState {
        let focused = self.input.interaction.focused_node_id == Some(node);
        let Some(control) = self.controls.control(node) else {
            return NativeSelectorState {
                focused,
                disabled: self.controls.grouping_disabled.get(&node).copied(),
                ..NativeSelectorState::default()
            };
        };
        let store = &self.input.input_values;
        let empty = store.get(node).is_none_or(str::is_empty);
        let checked_or_selected = match control.value {
            ControlValue::DefaultOn { .. } => store.is_checked(node),
            ControlValue::Option {
                select, selected, ..
            } => self.input.option_selected(node, select, selected),
            _ => false,
        };
        let mutable_text = (control.is_text_control()
            || control.kind == ControlKind::Input(InputKind::Number))
            && !control.disabled
            && !control.readonly;
        let required = matches!(
            control.value,
            ControlValue::Editable { .. }
                | ControlValue::DefaultOn { .. }
                | ControlValue::Select { .. }
        )
        .then_some(control.required);
        NativeSelectorState {
            focused,
            disabled: Some(
                control.disabled
                    || matches!(control.value,
                        ControlValue::Option { select: Some(select), .. }
                            if self.controls.control(select).is_some_and(|parent| parent.disabled)
                    ),
            ),
            required,
            checked_or_selected,
            mutable_text,
            showing_placeholder: control.has_placeholder && empty,
            valid: None,
        }
    }
}

impl NativeSelectorStateProvider for ControlSelectorState<'_> {
    fn native_selector_state(&self, node: Id) -> NativeSelectorState {
        NativeSelectorState {
            valid: self.validity(node),
            ..self.control_state(node)
        }
    }

    fn native_selector_state_for(
        &self,
        node: Id,
        class: NativeStatePseudoClass,
    ) -> NativeSelectorState {
        match class {
            NativeStatePseudoClass::Valid | NativeStatePseudoClass::Invalid => {
                NativeSelectorState {
                    valid: self.validity(node),
                    ..NativeSelectorState::default()
                }
            }
            _ => self.control_state(node),
        }
    }
}
