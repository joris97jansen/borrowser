use html::internal::Id;

use super::{CommittedInputDocument, Tab};
use crate::form_controls::{TextEditCommand, TextEditError};

/// An internal command target from one committed tab document revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextEditTarget {
    document: CommittedInputDocument,
    node: Id,
}

impl Tab {
    /// Resolve a current text control for an internal interaction or test command.
    pub fn text_edit_target(&self, node: Id) -> Option<TextEditTarget> {
        self.page.form_controls.text_control(node)?;
        Some(TextEditTarget {
            document: self.committed_input_document()?,
            node,
        })
    }

    /// Edit a committed control. The result indicates whether its presentation
    /// changed and a retained paint/frame update was requested.
    pub fn edit_text_control(
        &mut self,
        target: TextEditTarget,
        command: TextEditCommand<'_>,
    ) -> Result<bool, TextEditError> {
        if self.committed_input_document() != Some(target.document) {
            return Err(TextEditError::StaleTarget);
        }
        let revision = self.document_input.input_values.value_revision(target.node);
        let changed = self.page.form_controls.edit_text(
            self.document_input.input_values.inner_mut(),
            target.node,
            command,
        )?;
        if changed {
            self.document_input
                .interaction
                .text_edit_applied(target.node);
            if self.document_input.input_values.value_revision(target.node) != revision {
                self.page.invalidate_native_style();
            }
            self.request_input_state_paint();
        }
        Ok(changed)
    }
}
