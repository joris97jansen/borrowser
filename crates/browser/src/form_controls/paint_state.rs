use std::collections::HashMap;

use gfx::paint::{ControlPaintState, ControlPaintStateProvider};
use html::internal::Id;

use super::FormControlIndex;

pub(crate) struct FormControlPaintState<'a> {
    controls: &'a FormControlIndex,
    picks: &'a HashMap<Id, Id>,
}

impl FormControlIndex {
    pub(crate) fn select_captions_changed(&self, previous: &Self, picks: &HashMap<Id, Id>) -> bool {
        self.controls
            .iter()
            .filter(|control| control.kind == html::internal::ControlKind::Select)
            .any(|control| {
                self.selected_caption(control.node, picks)
                    != previous.selected_caption(control.node, picks)
            })
    }

    fn selected_caption(&self, owner: Id, picks: &HashMap<Id, Id>) -> Option<&str> {
        picks
            .get(&owner)
            .or_else(|| self.single_select_defaults.get(&owner))
            .and_then(|option| self.single_select_options.get(option))
            .map(String::as_str)
    }

    pub(crate) fn paint_state<'a>(
        &'a self,
        picks: &'a HashMap<Id, Id>,
    ) -> FormControlPaintState<'a> {
        FormControlPaintState {
            controls: self,
            picks,
        }
    }
}

impl ControlPaintStateProvider for FormControlPaintState<'_> {
    fn control_paint_state(&self, owner: Id) -> ControlPaintState<'_> {
        let Some(control) = self.controls.control(owner) else {
            return ControlPaintState::default();
        };
        ControlPaintState {
            disabled: control.disabled,
            readonly: control.readonly,
            selected_label: self.controls.selected_caption(owner, self.picks),
        }
    }
}
