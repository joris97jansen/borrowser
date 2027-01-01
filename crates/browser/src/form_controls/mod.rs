mod activation;
mod debug;
mod dom;
mod index;
mod paint_state;
mod seed;
mod selector_state;
mod submission;
mod text_edit;
mod validation;

pub(crate) use activation::ControlEffect;
pub use dom::{InputControlType, input_control_type};
pub use index::FormControlIndex;
pub use input_core::TextEditCommand;
pub(crate) use seed::reconcile_input_state_from_dom;
pub use seed::seed_input_state_from_dom;
pub(crate) use selector_state::ControlSelectorState;
pub use submission::{
    ControlActivation, FormSubmissionAttempt, FormSubmissionError, FormSubmissionHandoff,
    NativeFormRequest, NativeFormSubmission,
};
pub use text_edit::TextEditError;

#[cfg(test)]
mod tests;
