use core_types::{DomHandle, DomVersion, RequestId, TabId};
use html::internal::Id;

use super::Tab;
use crate::form_controls::{TextEditCommand, TextEditError};
use crate::rendering::{IntrinsicRenderInvalidationSource, render_intrinsic_invalidation_request};

/// An internal command target from one committed tab document revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextEditTarget {
    document: CommittedDocument,
    node: Id,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CommittedDocument {
    tab: TabId,
    request: RequestId,
    handle: DomHandle,
    version: DomVersion,
}

impl Tab {
    /// Resolve a current text control for an internal interaction or test command.
    pub fn text_edit_target(&self, node: Id) -> Option<TextEditTarget> {
        self.page.form_controls.text_control(node)?;
        Some(TextEditTarget {
            document: self.text_edit_document()?,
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
        if self.text_edit_document() != Some(target.document) {
            return Err(TextEditError::StaleTarget);
        }
        let changed = self.page.form_controls.edit_text(
            self.document_input.input_values.inner_mut(),
            target.node,
            command,
        )?;
        if changed {
            self.document_input
                .interaction
                .text_edit_applied(target.node);
            self.request_input_state_paint();
        }
        Ok(changed)
    }

    pub(super) fn request_input_state_paint(&mut self) {
        self.request_render_work(render_intrinsic_invalidation_request(
            IntrinsicRenderInvalidationSource::InputStateChanged,
        ));
    }

    fn text_edit_document(&self) -> Option<CommittedDocument> {
        Some(CommittedDocument {
            tab: self.tab_id,
            request: self.active_document_request_id()?,
            handle: self.dom_handle?,
            version: self.dom_version,
        })
    }
}
