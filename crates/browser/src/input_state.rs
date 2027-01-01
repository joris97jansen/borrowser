use std::collections::HashMap;

use gfx::input::{InputValueStore, InteractionState};

use html::internal::Id;

use crate::focus::DocumentFocus;

/// Document-scoped input state owned by the browser layer.
///
/// Lifecycle policy:
/// - Cleared when an eligible replacement document is activated.
/// - Preserved while a navigation is pending or completes without replacement.
/// - Preserved on same-document navigations (e.g. fragment-only).
#[derive(Debug, Default)]
pub struct DocumentInputState {
    pub input_values: InputValueStore,
    pub interaction: InteractionState,
    pub(crate) focus: DocumentFocus,
    /// Most recent user choice for a single select, keyed by select node.
    pub(crate) option_picks: HashMap<Id, Id>,
}

impl DocumentInputState {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn option_selected(&self, node: Id, select: Option<Id>, selected: bool) -> bool {
        select
            .and_then(|select| self.option_picks.get(&select))
            .map_or(selected, |picked| *picked == node)
    }

    pub fn clear_for_navigation(&mut self) {
        self.input_values.clear();
        self.option_picks.clear();
        self.interaction.clear_for_navigation();
        self.focus = DocumentFocus::default();
    }
}
