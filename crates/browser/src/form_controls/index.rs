use gfx::input::{FormControlHandler, InputValueStore, from_input_id, to_input_id};
use html::internal::{FormControl, FormElement, Id};
use input_core::{InputId, InputStore, InputValueStore as CoreInputValueStore, TextEditCommand};
use std::{
    collections::HashMap,
    fmt::{self, Write},
    sync::Arc,
};

#[derive(Clone, Default)]
pub struct FormControlIndex {
    pub(super) radio: RadioGroupIndex,
    pub(super) elements: Arc<Vec<FormElement>>,
    pub(super) controls: Arc<Vec<FormControl>>,
    pub(super) text_by_id: Arc<HashMap<Id, usize>>,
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
        self.text_by_id.get(&id).map(|&index| &self.controls[index])
    }

    pub fn click_radio(&self, store: &mut InputValueStore, radio_id: Id) -> bool {
        self.radio.click(store, radio_id)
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

    pub(super) fn register_radio(
        &mut self,
        key: Option<RadioGroupKey>,
        radio_id: Id,
    ) -> Option<usize> {
        key.map(|key| self.radio.register(key, radio_id))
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

    fn on_radio_clicked(&self, store: &mut CoreInputValueStore, radio_id: InputId) -> bool {
        // Convert InputId to html::internal::Id for group lookup, then use InputId for store operations
        self.radio.click_with_core(store, radio_id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct RadioGroupKey {
    pub(super) owner: Option<Id>,
    pub(super) name: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct RadioGroupIndex {
    group_by_key: HashMap<RadioGroupKey, usize>,
    group_by_radio: HashMap<Id, usize>,
    groups: Vec<Vec<Id>>,
}

impl RadioGroupIndex {
    fn ensure_group_id(&mut self, key: RadioGroupKey) -> usize {
        if let Some(id) = self.group_by_key.get(&key) {
            return *id;
        }

        let id = self.groups.len();
        self.groups.push(Vec::new());
        self.group_by_key.insert(key, id);
        id
    }

    pub(super) fn register(&mut self, key: RadioGroupKey, radio_id: Id) -> usize {
        let group_id = self.ensure_group_id(key);
        self.add_radio_to_group(group_id, radio_id);
        group_id
    }

    fn add_radio_to_group(&mut self, group_id: usize, radio_id: Id) {
        // Map the radio -> group (last write wins). If the radio was previously in a different
        // group, remove it there so stale membership vectors cannot desync toggling behavior.
        let prev = self.group_by_radio.insert(radio_id, group_id);

        if let Some(old_group) = prev.filter(|old| *old != group_id)
            && let Some(old_members) = self.groups.get_mut(old_group)
        {
            old_members.retain(|&id| id != radio_id);
        }

        // Only push into members list the first time we see this radio in this group.
        if prev != Some(group_id)
            && let Some(members) = self.groups.get_mut(group_id)
        {
            members.push(radio_id);
        }
    }

    pub(super) fn click(&self, store: &mut InputValueStore, radio_id: Id) -> bool {
        let Some(group_id) = self.group_by_radio.get(&radio_id).copied() else {
            return store.set_checked(radio_id, true);
        };

        let Some(members) = self.groups.get(group_id) else {
            return store.set_checked(radio_id, true);
        };

        let mut changed = false;
        for &id in members {
            changed |= store.set_checked(id, id == radio_id);
        }
        changed
    }

    /// Version of `click` that works with `InputStore` trait and `InputId`.
    ///
    /// Converts `InputId` to `html::internal::Id` for group lookup, then uses the
    /// `InputStore` trait methods with `InputId` for store operations.
    pub(super) fn click_with_core<S: InputStore>(&self, store: &mut S, radio_id: InputId) -> bool {
        let html_id = from_input_id(radio_id);
        let Some(group_id) = self.group_by_radio.get(&html_id).copied() else {
            return store.set_checked(radio_id, true);
        };

        let Some(members) = self.groups.get(group_id) else {
            return store.set_checked(radio_id, true);
        };

        let mut changed = false;
        for &id in members {
            let member_input_id = to_input_id(id);
            changed |= store.set_checked(member_input_id, id == html_id);
        }
        changed
    }
}
