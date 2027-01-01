use super::InputValueStore;
use super::state_utils::selection_range;
use crate::id::InputId;
use crate::selection::SelectionRange;
use crate::state::InputState;
use crate::text::clamp_to_char_boundary;

impl InputValueStore {
    /// Returns `true` if an entry exists for this input.
    pub fn has(&self, id: InputId) -> bool {
        self.values.contains_key(&id)
    }

    /// Get the full state tuple for an input.
    ///
    /// Returns `(value, caret, selection, scroll_x, scroll_y)` if the input exists.
    pub fn get_state(
        &self,
        id: InputId,
    ) -> Option<(&str, usize, Option<SelectionRange>, f32, f32)> {
        self.values.get(&id).map(|state| {
            let selection = selection_range(&state.value, state.selection_anchor, state.caret);
            (
                state.value.as_str(),
                state.caret,
                selection,
                state.scroll_x,
                state.scroll_y,
            )
        })
    }

    /// Monotonic revision counter for the input's value.
    ///
    /// Increments on any text change. Useful for cache invalidation.
    pub fn value_revision(&self, id: InputId) -> u64 {
        self.values
            .get(&id)
            .map(|state| state.value_rev)
            .unwrap_or(0)
    }

    /// Returns the stored value for this input, if any.
    pub fn get(&self, id: InputId) -> Option<&str> {
        self.values.get(&id).map(|state| state.value.as_str())
    }

    /// Returns the current caret byte index for this input, if any.
    pub fn caret(&self, id: InputId) -> Option<usize> {
        self.values.get(&id).map(|state| state.caret)
    }

    /// Returns `true` if this checkbox/radio input is checked.
    pub fn is_checked(&self, id: InputId) -> bool {
        self.values.get(&id).is_some_and(|state| state.checked)
    }

    /// Set the checked state for a checkbox/radio input.
    ///
    /// Returns `true` if the state actually changed.
    pub fn set_checked(&mut self, id: InputId, checked: bool) -> bool {
        self.with_state_mut(id, |state| {
            let changed = state.checked != checked;
            state.dirty_checked = true;
            state.checked = checked;
            changed
        })
    }

    pub fn is_checked_dirty(&self, id: InputId) -> bool {
        self.values
            .get(&id)
            .is_some_and(|state| state.dirty_checked)
    }

    /// Write checkedness while resolving markup defaults and radio conflicts.
    pub fn set_reconciled_checked(&mut self, id: InputId, checked: bool) {
        self.with_state_mut(id, |state| state.checked = checked);
    }

    /// Restore the resolved default checkedness and clear the dirty flag.
    pub fn reset_checked(&mut self, id: InputId, checked: bool) -> bool {
        self.with_state_mut(id, |state| {
            let changed = state.checked != checked;
            state.checked = checked;
            state.dirty_checked = false;
            changed
        })
    }

    /// Toggle the checked state for a checkbox/radio input.
    ///
    /// Returns `true` if the state changed (which is always true for toggle).
    pub fn toggle_checked(&mut self, id: InputId) -> bool {
        self.with_state_mut(id, |state| {
            let new_value = !state.checked;
            let changed = state.checked != new_value;
            state.dirty_checked = true;
            state.checked = new_value;
            changed
        })
    }

    /// Ensure an entry exists with the initial checked state.
    ///
    /// If an entry already exists, this is a no-op.
    pub fn ensure_initial_checked(&mut self, id: InputId, initial_checked: bool) {
        self.values.entry(id).or_insert(InputState {
            checked: initial_checked,
            ..InputState::default()
        });
    }

    /// Set/overwrite the value for this input.
    ///
    /// This resets the caret to the end and clears any selection.
    pub fn set(&mut self, id: InputId, value: String) {
        self.replace_value(id, value, true);
    }

    /// Use the current default for a value that has never been edited.
    /// Returns whether an existing current value changed.
    pub fn reconcile_default_value(&mut self, id: InputId, value: &str) -> bool {
        match self.values.get(&id) {
            None => {
                self.ensure_initial(id, value.to_owned());
                false
            }
            Some(state) if !state.dirty_value && state.value != value => {
                self.replace_value(id, value.to_owned(), false);
                true
            }
            Some(_) => false,
        }
    }

    /// Restore a sanitized default and allow later default changes to take effect.
    pub fn reset_value(&mut self, id: InputId, value: &str) -> bool {
        if self.get(id) == Some(value) {
            self.with_existing_state_mut(id, |state| {
                state.dirty_value = false;
                state.user_edited_value = false;
            });
            false
        } else {
            self.replace_value(id, value.to_owned(), false);
            true
        }
    }

    pub fn is_value_dirty(&self, id: InputId) -> bool {
        self.values.get(&id).is_some_and(|state| state.dirty_value)
    }

    /// Whether the last actual value change came from a user edit.
    pub fn is_value_user_edited(&self, id: InputId) -> bool {
        self.values
            .get(&id)
            .is_some_and(|state| state.user_edited_value)
    }

    /// Assigning the current value still disconnects it from the authored default.
    pub fn mark_value_dirty(&mut self, id: InputId) {
        self.with_existing_state_mut(id, |state| state.dirty_value = true);
    }

    pub fn remove(&mut self, id: InputId) {
        self.values.remove(&id);
    }

    fn replace_value(&mut self, id: InputId, value: String, dirty_value: bool) {
        let caret = value.len();
        let (checked, dirty_checked) = self
            .values
            .get(&id)
            .map_or((false, false), |state| (state.checked, state.dirty_checked));
        let value_rev = self
            .values
            .get(&id)
            .map(|state| state.value_rev.wrapping_add(1))
            .unwrap_or(0);
        self.values.insert(
            id,
            InputState {
                value,
                dirty_value,
                user_edited_value: false,
                value_rev,
                checked,
                dirty_checked,
                caret,
                selection_anchor: None,
                scroll_x: 0.0,
                scroll_y: 0.0,
            },
        );
    }

    /// Ensure an entry exists; if missing, inserts the provided initial value.
    pub fn ensure_initial(&mut self, id: InputId, initial: String) {
        let caret = clamp_to_char_boundary(&initial, initial.len());
        self.values.entry(id).or_insert(InputState {
            value: initial,
            dirty_value: false,
            user_edited_value: false,
            value_rev: 0,
            checked: false,
            dirty_checked: false,
            caret,
            selection_anchor: None,
            scroll_x: 0.0,
            scroll_y: 0.0,
        });
    }
}
