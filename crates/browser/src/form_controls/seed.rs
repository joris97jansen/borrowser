use super::index::{FormControlIndex, IndexedControl, RadioGroupIndex, RadioGroupKey};
use gfx::input::{InputValueStore, to_input_id};
use html::{
    Node,
    internal::{
        ControlKind, ControlValue, FormDiscovery, FormGroup, Id, InputKind,
        discover_forms_and_controls,
    },
};
use std::collections::{HashMap, hash_map::Entry};

pub fn seed_input_state_from_dom(store: &mut InputValueStore, dom: &Node) -> FormControlIndex {
    reconcile_input_state_from_dom(store, dom, None, |_| {}).0
}

pub(crate) fn reconcile_input_state_from_dom(
    store: &mut InputValueStore,
    dom: &Node,
    previous: Option<&FormControlIndex>,
    mut retire_target: impl FnMut(Id),
) -> (FormControlIndex, bool) {
    let FormDiscovery {
        elements,
        controls,
        grouping,
    } = discover_forms_and_controls(dom);
    let mut radio = RadioGroupIndex::default();
    let mut radio_groups = HashMap::new();
    let mut previous_controls: HashMap<_, _> = previous
        .into_iter()
        .flat_map(|index| index.controls.iter())
        .map(|control| (control.node, control))
        .collect();
    let mut listed = elements.iter();

    let mut by_id = HashMap::with_capacity(controls.len());
    let mut text_value_changed = false;
    for (position, control) in controls.iter().enumerate() {
        let id = control.node;
        let owner = listed
            .find(|element| element.node == id)
            .and_then(|element| element.ownership.owner());
        by_id.insert(id, IndexedControl { position, owner });
        let previous_control = previous_controls.remove(&id);
        if previous_control.is_some_and(|previous| previous.kind != control.kind) {
            store.inner_mut().remove(to_input_id(id));
            retire_target(id);
        }
        let is_text = control.is_text_control();
        if control.disabled {
            if is_text {
                store.blur(id);
            }
            retire_target(id);
        }
        if let Some(initial) = control.initial_editable_value() {
            let changed = store
                .inner_mut()
                .reconcile_default_value(to_input_id(id), &initial);
            text_value_changed |= is_text && changed;
        }
        if let ControlValue::DefaultOn {
            default_checked, ..
        } = control.value
        {
            let input_id = to_input_id(id);
            // Standalone seeding accepts prepopulated state without an earlier publication.
            let live_edit =
                store.inner().is_checked_dirty(input_id) || (previous.is_none() && store.has(id));
            let default_unchanged = previous_control.is_some_and(|previous| {
                previous.kind == control.kind
                    && matches!(previous.value, ControlValue::DefaultOn { default_checked: old, .. } if old == default_checked)
            });
            // A group transition can clear a clean radio. Unchanged markup
            // supplies no new default when that radio survives publication.
            if !(live_edit || default_unchanged && store.has(id)) {
                store
                    .inner_mut()
                    .set_reconciled_checked(input_id, default_checked);
            }
            if control.kind == ControlKind::Input(InputKind::Radio) {
                let key = control
                    .name
                    .as_ref()
                    .filter(|name| !name.is_empty())
                    .map(|name| RadioGroupKey {
                        owner,
                        name: name.clone(),
                    });
                let group_id = key.map(|key| radio.register(key, id, default_checked));
                if let Some(group) = group_id
                    && store.is_checked(id)
                {
                    reconcile_radio_selection(store, radio_groups.entry(group), id, live_edit);
                }
            }
        }
    }
    for id in previous_controls.into_keys() {
        store.inner_mut().remove(to_input_id(id));
        retire_target(id);
    }
    let label_controls = grouping.entries.iter().filter_map(|entry| match entry {
        FormGroup::Label(label) => Some((label.node, label.association.control()?)),
        _ => None,
    });
    let index = FormControlIndex {
        elements: elements.into(),
        controls: controls.into(),
        by_id: by_id.into(),
        radio: radio.into(),
        label_controls: label_controls.collect::<HashMap<_, _>>().into(),
        grouping: grouping.into(),
    };
    (index, text_value_changed)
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
