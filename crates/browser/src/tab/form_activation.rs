use html::internal::Id;

use super::{CommittedInputDocument, Tab};
use crate::form_controls::{
    ControlActivation, ControlEffect, FormSubmissionAttempt, FormSubmissionError,
    FormSubmissionHandoff, NativeFormRequest,
};

/// An internal native activation target from one committed tab document revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlActivationTarget {
    document: CommittedInputDocument,
    node: Id,
}

impl Tab {
    pub fn control_activation_target(&self, node: Id) -> Option<ControlActivationTarget> {
        Some(ControlActivationTarget {
            node: self.page.form_controls.activation_control(node)?.node,
            document: self.committed_input_document()?,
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
        match result {
            ControlEffect::NoChange => ControlActivation::NoChange,
            ControlEffect::StateChanged => {
                self.page.invalidate_native_style();
                self.request_input_state_paint();
                ControlActivation::StateChanged
            }
            ControlEffect::Submit { form, submitter } => {
                let outcome = self
                    .page
                    .dom
                    .as_deref()
                    .zip(self.page.addresses.as_ref())
                    .ok_or(FormSubmissionError::DocumentUnavailable)
                    .and_then(|(root, addresses)| {
                        self.page.form_controls.prepare_submission(
                            root,
                            addresses,
                            &self.document_input,
                            form,
                            submitter,
                        )
                    });
                let handoff = match &outcome {
                    Ok(submission) => match &submission.request {
                        NativeFormRequest::Get { url } => match self.start_form_get(
                            url.clone(),
                            submission.initiator_url.clone(),
                            submission.requesting_origin.clone(),
                        ) {
                            Ok(Some(id)) => FormSubmissionHandoff::Queued(id),
                            Ok(None) => FormSubmissionHandoff::SameDocument,
                            Err(error) => FormSubmissionHandoff::NavigationRejected(error),
                        },
                        NativeFormRequest::PostUrlEncoded { .. } => {
                            self.set_navigation_notice(Some(
                                "POST form loading is unsupported".into(),
                            ));
                            FormSubmissionHandoff::PostDeferred
                        }
                    },
                    Err(error) => {
                        let description = match error {
                            FormSubmissionError::InvalidControls(controls) => {
                                format!("Form has {} invalid control(s)", controls.len())
                            }
                            FormSubmissionError::InvalidAction(failure) => {
                                format!("Form action rejected: {:?}", failure.kind)
                            }
                            _ => format!("Form submission rejected: {error:?}"),
                        };
                        self.set_navigation_notice(Some(description));
                        FormSubmissionHandoff::PreparationRejected
                    }
                };
                ControlActivation::Submit(Box::new(FormSubmissionAttempt {
                    form,
                    submitter,
                    outcome,
                    handoff,
                }))
            }
        }
    }
}
