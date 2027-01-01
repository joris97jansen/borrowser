use html::internal::Id;

use super::{CommittedInputDocument, Tab};
use crate::form_controls::ControlActivation;

/// An internal native activation target from one committed tab document revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlActivationTarget {
    document: CommittedInputDocument,
    node: Id,
}

impl Tab {
    pub fn control_activation_target(&self, node: Id) -> Option<ControlActivationTarget> {
        self.page.form_controls.control(node)?;
        Some(ControlActivationTarget {
            document: self.committed_input_document()?,
            node,
        })
    }

    /// Apply a native action. Stale targets are inert.
    pub fn activate_control(&mut self, target: ControlActivationTarget) -> ControlActivation {
        if self.committed_input_document() != Some(target.document) {
            return ControlActivation::NoChange;
        }
        let result = self
            .page
            .form_controls
            .activate(&mut self.document_input, target.node);
        if result == ControlActivation::StateChanged {
            self.request_input_state_paint();
        }
        result
    }
}
