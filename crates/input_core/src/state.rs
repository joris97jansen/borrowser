//! Internal input state representation.
//!
//! This module contains the per-input state that is stored in the InputValueStore.

/// Internal state for a single input element.
///
/// This is not exposed publicly; it is managed by [`InputValueStore`](crate::InputValueStore).
#[derive(Clone)]
pub(crate) struct InputState {
    /// The current text value.
    pub value: String,

    /// Whether a value assignment or actual text edit has occurred.
    pub dirty_value: bool,

    /// Whether a user edit last changed the current text value.
    pub user_edited_value: bool,

    /// Monotonic revision counter, incremented on any text change.
    /// Useful for cache invalidation.
    pub value_rev: u64,

    /// For checkbox/radio inputs: whether the control is checked.
    pub checked: bool,

    /// Whether a checked state was assigned through the interaction store.
    pub dirty_checked: bool,

    /// Caret position as a byte index into `value` (always on a UTF-8 char boundary).
    pub caret: usize,

    /// Selection anchor as a byte index into `value` (UTF-8 char boundary).
    ///
    /// When `Some(anchor)`, the selection range is `min(anchor, caret)..max(anchor, caret)`.
    pub selection_anchor: Option<usize>,

    /// Horizontal scroll offset in px for single-line inputs.
    pub scroll_x: f32,

    /// Vertical scroll offset in px for multi-line text controls.
    pub scroll_y: f32,
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            value: String::new(),
            dirty_value: false,
            user_edited_value: false,
            value_rev: 0,
            checked: false,
            dirty_checked: false,
            caret: 0,
            selection_anchor: None,
            scroll_x: 0.0,
            scroll_y: 0.0,
        }
    }
}
