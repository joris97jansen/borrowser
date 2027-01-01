mod activation;
mod debug;
mod dom;
mod index;
mod seed;
mod text_edit;

pub use activation::ControlActivation;
pub use dom::{InputControlType, input_control_type};
pub use index::FormControlIndex;
pub use input_core::TextEditCommand;
pub(crate) use seed::reconcile_input_state_from_dom;
pub use seed::seed_input_state_from_dom;
pub use text_edit::TextEditError;

#[cfg(test)]
mod tests;
