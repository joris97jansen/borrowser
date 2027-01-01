use super::index::{FormControlIndex, RadioGroupKey};
use gfx::input::{InputValueStore, to_input_id};
use html::{
    Node,
    internal::{ControlKind, ControlValue, Id, InputKind, discover_forms_and_controls},
};
use std::collections::{HashMap, hash_map::Entry};

pub fn seed_input_state_from_dom(store: &mut InputValueStore, dom: &Node) -> FormControlIndex {
    reconcile_input_state_from_dom(store, dom, None, |_| {})
}

pub(crate) fn reconcile_input_state_from_dom(
    store: &mut InputValueStore,
    dom: &Node,
    previous: Option<&FormControlIndex>,
    mut retire_target: impl FnMut(Id),
) -> FormControlIndex {
    let (elements, controls) = discover_forms_and_controls(dom);
    let mut index = FormControlIndex::default();
    let mut radio_groups = HashMap::new();
    let mut previous_kinds: HashMap<_, _> = previous
        .into_iter()
        .flat_map(|index| index.controls.iter())
        .map(|control| (control.node, control.kind))
        .collect();
    let mut listed = elements.iter();

    for control in &controls {
        let id = control.node;
        if previous_kinds
            .remove(&id)
            .is_some_and(|kind| kind != control.kind)
        {
            store.inner_mut().remove(to_input_id(id));
            retire_target(id);
        }
        if let Some(initial) = control.initial_editable_value() {
            store
                .inner_mut()
                .reconcile_default_value(to_input_id(id), &initial);
        }
        if let ControlValue::DefaultOn {
            default_checked, ..
        } = control.value
        {
            let input_id = to_input_id(id);
            // Standalone seeding accepts prepopulated state without an earlier publication.
            let preserve =
                store.inner().is_checked_dirty(input_id) || (previous.is_none() && store.has(id));
            if !preserve {
                store
                    .inner_mut()
                    .set_reconciled_checked(input_id, default_checked);
            }
            if control.kind == ControlKind::Input(InputKind::Radio) {
                let owner = listed
                    .find(|element| element.node == id)
                    .and_then(|element| element.ownership.owner());
                let key = control
                    .name
                    .as_ref()
                    .filter(|name| !name.is_empty())
                    .map(|name| RadioGroupKey {
                        owner,
                        name: name.clone(),
                    });
                let group_id = index.register_radio(key, id);
                if let Some(group) = group_id
                    && store.is_checked(id)
                {
                    reconcile_radio_selection(store, radio_groups.entry(group), id, preserve);
                }
            }
        }
    }
    for id in previous_kinds.into_keys() {
        store.inner_mut().remove(to_input_id(id));
        retire_target(id);
    }
    index.elements = elements.into();
    index.controls = controls.into();
    index
}

fn reconcile_radio_selection(
    store: &mut InputValueStore,
    entry: Entry<'_, usize, (Id, bool)>,
    id: Id,
    preserve: bool,
) {
    match entry {
        Entry::Vacant(entry) => {
            entry.insert((id, preserve));
        }
        Entry::Occupied(mut entry) => {
            let (selected, locked) = *entry.get();
            // Live selection wins over defaults. Among defaults, the last authored check wins.
            let unchecked = if locked {
                id
            } else {
                entry.insert((id, preserve));
                selected
            };
            store
                .inner_mut()
                .set_reconciled_checked(to_input_id(unchecked), false);
        }
    }
}
