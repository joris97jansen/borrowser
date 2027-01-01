use css::ComputedStyleResolutionError;
use html::internal::Id;

use super::{CommittedInputDocument, Tab};
use crate::{
    focus::{FocusDirection, FocusReason},
    rendering::prepare_page_frame,
};

/// An internal direct-focus target tied to one committed document revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusTarget {
    document: CommittedInputDocument,
    node: Id,
}

impl Tab {
    /// Resolve a current focusable element, including negative tabindex targets.
    pub fn focus_target(
        &mut self,
        node: Id,
    ) -> Result<Option<FocusTarget>, ComputedStyleResolutionError> {
        let Some(document) = self.committed_input_document() else {
            return Ok(None);
        };
        self.refresh_document_focus()?;
        Ok(self
            .document_input
            .focus
            .contains(node)
            .then_some(FocusTarget { document, node }))
    }

    /// Focus a target in the current revision. Returns true if focus changed.
    pub fn focus_element(
        &mut self,
        target: FocusTarget,
    ) -> Result<bool, ComputedStyleResolutionError> {
        if self.committed_input_document() != Some(target.document) {
            return Ok(false);
        }
        self.refresh_document_focus()?;
        let changed = self
            .document_input
            .set_document_focus(Some(target.node), FocusReason::Direct);
        if changed {
            self.page.invalidate_native_style();
            self.request_input_state_paint();
        }
        Ok(changed)
    }

    pub fn move_focus(
        &mut self,
        direction: FocusDirection,
    ) -> Result<bool, ComputedStyleResolutionError> {
        if self.committed_input_document().is_none() {
            return Ok(false);
        }
        self.refresh_document_focus()?;
        let changed = self.document_input.step_focus(direction);
        if changed {
            self.page.invalidate_native_style();
            self.request_input_state_paint();
        }
        Ok(changed)
    }

    /// Bounded, read-only snapshot of the last reconciled focus order.
    /// Tab positions are zero-based and a new publication clears the index.
    pub fn focus_debug_snapshot(&self, max_rows: usize) -> Option<String> {
        self.committed_input_document()?;
        Some(
            self.document_input
                .focus
                .debug_snapshot(self.document_input.interaction.focused_node_id, max_rows),
        )
    }

    fn refresh_document_focus(&mut self) -> Result<(), ComputedStyleResolutionError> {
        let Some(prepared) = prepare_page_frame(
            &mut self.page,
            self.pending_render_work.clone(),
            &self.document_input,
        )?
        else {
            return Ok(());
        };
        if prepared.reconcile_focus(&mut self.document_input) {
            self.page.invalidate_native_style();
            self.request_input_state_paint();
        }
        Ok(())
    }
}
