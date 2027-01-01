use gfx::input::{FormControlHandler, InputValueStore, to_input_id};
use html::internal::{ControlKind, FormControl, FormElement, FormGrouping, Id, InputKind};
use input_core::{InputValueStore as CoreInputValueStore, TextEditCommand};
use layout::HitKind;
use std::{
    collections::HashMap,
    fmt::{self, Write},
    sync::Arc,
};

#[derive(Clone, Default)]
pub struct FormControlIndex {
    pub(super) radio: Arc<RadioGroupIndex>,
    pub(super) elements: Arc<Vec<FormElement>>,
    pub(super) controls: Arc<Vec<FormControl>>,
    pub(super) by_id: Arc<HashMap<Id, IndexedControl>>,
    pub(super) grouping: Arc<FormGrouping>,
    pub(super) grouping_disabled: Arc<HashMap<Id, bool>>,
    pub(super) single_select_options: Arc<HashMap<Id, String>>,
    pub(super) single_select_defaults: Arc<HashMap<Id, Id>>,
    pub(super) label_controls: Arc<HashMap<Id, Id>>,
}

pub(super) struct IndexedControl {
    pub(super) position: usize,
    pub(super) owner: Option<Id>,
}

impl fmt::Debug for FormControlIndex {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FormControlIndex")
            .field("element_count", &self.elements.len())
            .field("control_count", &self.controls.len())
            .finish_non_exhaustive()
    }
}

impl FormControlIndex {
    pub(crate) fn text_control(&self, id: Id) -> Option<&FormControl> {
        self.control(id).filter(|control| control.is_text_control())
    }

    pub(crate) fn control(&self, id: Id) -> Option<&FormControl> {
        self.by_id
            .get(&id)
            .map(|entry| &self.controls[entry.position])
    }

    pub(crate) fn activation_control(&self, node: Id) -> Option<&FormControl> {
        self.control(self.label_controls.get(&node).copied().unwrap_or(node))
    }

    pub fn click_radio(&self, store: &mut InputValueStore, radio_id: Id) -> bool {
        self.activate_checkable(store.inner_mut(), radio_id, HitKind::Radio)
            .unwrap_or(false)
    }

    pub(super) fn activate_checkable(
        &self,
        store: &mut CoreInputValueStore,
        id: Id,
        kind: HitKind,
    ) -> Option<bool> {
        let control = self.control(id)?;
        if control.disabled {
            return None;
        }
        match (control.kind, kind) {
            (ControlKind::Input(InputKind::Checkbox), HitKind::Checkbox) => {
                Some(store.toggle_checked(to_input_id(id)))
            }
            (ControlKind::Input(InputKind::Radio), HitKind::Radio) => {
                Some(self.radio.select(store, id))
            }
            _ => None,
        }
    }

    pub(crate) fn ownership_debug_snapshot(&self, max_rows: usize) -> String {
        let total = self.elements.len();
        let mut snapshot = format!("FormOwnership {{ total={total}\n");
        for element in self.elements.iter().take(max_rows) {
            writeln!(
                snapshot,
                "    node={} kind={:?} ownership={:?}",
                element.node.0, element.kind, element.ownership,
            )
            .expect("writing to String");
        }
        if total > max_rows {
            writeln!(snapshot, "    omitted={}", total - max_rows).expect("writing to String");
        }
        snapshot.push('}');
        snapshot
    }
}

impl FormControlHandler<CoreInputValueStore> for FormControlIndex {
    fn accepts_text_focus(&self, id: Id) -> bool {
        self.text_control(id)
            .is_some_and(|control| !control.disabled)
    }

    fn on_text_edit(
        &self,
        store: &mut CoreInputValueStore,
        id: Id,
        command: TextEditCommand<'_>,
    ) -> bool {
        self.edit_text(store, id, command).unwrap_or(false)
    }

    fn accepts_control_press(&self, id: Id) -> bool {
        self.control(id).is_some_and(|control| !control.disabled)
    }

    fn pointer_label(&self, source: Id) -> Option<Id> {
        let label = *self.grouping.pointer_labels.get(&source)?;
        self.activation_control(label)
            .filter(|control| !control.disabled)
            .map(|_| label)
    }

    fn on_checkable_activated(
        &self,
        store: &mut CoreInputValueStore,
        id: Id,
        kind: HitKind,
    ) -> Option<bool> {
        self.activate_checkable(store, id, kind)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct RadioGroupKey {
    pub(super) owner: Option<Id>,
    pub(super) name: String,
}

#[derive(Debug, Default)]
pub(super) struct RadioGroupIndex {
    group_by_key: HashMap<RadioGroupKey, usize>,
    group_by_radio: HashMap<Id, usize>,
    groups: Vec<RadioGroup>,
}

#[derive(Debug, Default)]
struct RadioGroup {
    members: Vec<Id>,
    default_checked: Option<Id>,
    required: bool,
}

impl RadioGroupIndex {
    /// Each radio is registered once while visiting the committed tree in order.
    pub(super) fn register(
        &mut self,
        key: RadioGroupKey,
        radio_id: Id,
        default_checked: bool,
        required: bool,
    ) -> usize {
        let group_id = *self.group_by_key.entry(key).or_insert_with(|| {
            let group_id = self.groups.len();
            self.groups.push(RadioGroup::default());
            group_id
        });
        self.group_by_radio.insert(radio_id, group_id);
        let group = &mut self.groups[group_id];
        group.members.push(radio_id);
        group.required |= required;
        if default_checked {
            group.default_checked = Some(radio_id);
        }
        group_id
    }

    pub(super) fn default_checked(&self, id: Id, authored: bool) -> bool {
        self.group_by_radio.get(&id).map_or(authored, |&group| {
            self.groups[group].default_checked == Some(id)
        })
    }

    pub(super) fn group_for(&self, id: Id) -> Option<usize> {
        self.group_by_radio.get(&id).copied()
    }

    pub(super) fn validation_states(&self, store: &InputValueStore) -> Vec<(bool, bool)> {
        self.groups
            .iter()
            .map(|group| {
                (
                    group.required,
                    group.members.iter().any(|&member| store.is_checked(member)),
                )
            })
            .collect()
    }

    fn select(&self, store: &mut CoreInputValueStore, id: Id) -> bool {
        let mut changed = store.set_checked(to_input_id(id), true);
        if let Some(&group) = self.group_by_radio.get(&id) {
            for &peer in &self.groups[group].members {
                let input = to_input_id(peer);
                if peer != id && store.is_checked(input) {
                    store.set_reconciled_checked(input, false);
                    changed = true;
                }
            }
        }
        changed
    }
}
