use std::borrow::Cow;

use gfx::input::to_input_id;
use html::internal::Id;
use input_core::{InputValueStore, TextEditCommand, next_cursor_boundary, prev_cursor_boundary};

use super::FormControlIndex;

// Bound new live text and command scratch space. An oversized authored value
// may still be shortened, or replaced with a value within the limit.
const MAX_EDIT_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEditError {
    StaleTarget,
    UnsupportedControl,
    Disabled,
    ReadOnly,
    LimitExceeded,
}

impl FormControlIndex {
    /// Returns whether the value or caret presentation changed.
    pub(crate) fn edit_text(
        &self,
        store: &mut InputValueStore,
        node: Id,
        command: TextEditCommand<'_>,
    ) -> Result<bool, TextEditError> {
        use TextEditCommand::{Backspace, Delete, Insert, MoveCaret, SetValue};

        let control = self
            .text_control(node)
            .ok_or(TextEditError::UnsupportedControl)?;
        let id = to_input_id(node);
        let (value, caret, selection, ..) = store
            .get_state(id)
            .ok_or(TextEditError::UnsupportedControl)?;

        if let SetValue(text) = command {
            check_payload_size(text)?;
            let text = control.sanitize_editable_value(text);
            if text.as_ref() == value {
                store.mark_value_dirty(id);
                return Ok(false);
            }
            store.set(id, text.into_owned());
            return Ok(true);
        }

        if control.disabled {
            return Err(TextEditError::Disabled);
        }
        if let MoveCaret(offset) = command {
            store.set_caret(id, offset, false);
            return Ok(store.caret(id) != Some(caret) || selection.is_some());
        }
        if control.readonly {
            return Err(TextEditError::ReadOnly);
        }

        let mut range = selection.map_or(caret..caret, |range| range.start..range.end);
        let replacement = match command {
            Insert(text) => {
                check_payload_size(text)?;
                let text = control.normalize_inserted_text(text);
                if text.is_empty() {
                    return Ok(false);
                }
                text
            }
            Backspace | Delete => {
                if range.is_empty() {
                    if matches!(command, Backspace) {
                        range.start = prev_cursor_boundary(value, caret);
                    } else {
                        range.end = next_cursor_boundary(value, caret);
                    }
                }
                if range.is_empty() {
                    return Ok(false);
                }
                Cow::Borrowed("")
            }
            SetValue(_) | MoveCaret(_) => unreachable!("command already handled"),
        };

        let remaining = value.len() - range.len();
        if replacement.len() > MAX_EDIT_BYTES.saturating_sub(remaining) {
            return Err(TextEditError::LimitExceeded);
        }
        let next_caret = range.start + replacement.len();
        if control.trims_text_value() {
            let mut candidate = String::with_capacity(remaining + replacement.len());
            candidate.push_str(&value[..range.start]);
            candidate.push_str(&replacement);
            candidate.push_str(&value[range.end..]);
            let (trimmed, next_caret) = control.trim_text_value(&candidate, next_caret);
            return Ok(store.replace_text(id, 0..value.len(), &trimmed, next_caret));
        }

        Ok(store.replace_text(id, range, &replacement, next_caret))
    }
}

fn check_payload_size(text: &str) -> Result<(), TextEditError> {
    if text.len() > MAX_EDIT_BYTES {
        return Err(TextEditError::LimitExceeded);
    }
    Ok(())
}
