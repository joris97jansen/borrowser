mod attributes;
mod budget;
mod complex;
mod compound;
mod dom;
mod limits;
mod list;
mod pseudo;
mod queries;
mod traversal;

pub(crate) use self::attributes::{
    compare_id_and_class_selector_values, id_and_class_selector_values_equal,
    matches_attribute_in_attributes, matches_class_in_attributes, matches_id_in_attributes,
};
pub(crate) use self::pseudo::text_is_document_whitespace;

pub use self::dom::{SelectorDomAttribute, SelectorMatchDom};
pub use self::limits::{SelectorMatchingLimitError, SelectorMatchingLimits};
pub use self::traversal::{
    AncestorElements, ElementChildren, NextSiblingElements, PreviousSiblingElements,
};
use html::ElementNamespace;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SelectorNamespaceConstraint {
    Unconstrained,
    Exact(ElementNamespace),
}

/// Matcher-facing DOM/query context for selector evaluation.
///
/// This context centralizes the DOM relationships and selector query semantics
/// the matcher is allowed to depend on. Future selector evaluation should use
/// this surface instead of issuing ad hoc DOM traversals directly against
/// `SelectorMatchDom`.
#[derive(Clone, Copy, Debug)]
pub struct SelectorMatchingContext<'a, D: SelectorMatchDom> {
    dom: &'a D,
    native_state: Option<&'a dyn crate::NativeSelectorStateProvider>,
    environment: super::SelectorMatchingEnvironment,
    limits: SelectorMatchingLimits,
    namespace_constraint: SelectorNamespaceConstraint,
}

impl<'a, D: SelectorMatchDom> SelectorMatchingContext<'a, D> {
    pub fn new(dom: &'a D, environment: super::SelectorMatchingEnvironment) -> Self {
        Self {
            dom,
            native_state: None,
            environment,
            limits: SelectorMatchingLimits::default(),
            namespace_constraint: SelectorNamespaceConstraint::Unconstrained,
        }
    }

    pub fn with_limits(
        dom: &'a D,
        environment: super::SelectorMatchingEnvironment,
        limits: SelectorMatchingLimits,
    ) -> Self {
        Self {
            dom,
            native_state: None,
            environment,
            limits,
            namespace_constraint: SelectorNamespaceConstraint::Unconstrained,
        }
    }

    pub fn with_native_state(
        mut self,
        state: Option<&'a dyn crate::NativeSelectorStateProvider>,
    ) -> Self {
        self.native_state = state;
        self
    }

    pub fn with_namespace_constraint(
        &self,
        namespace_constraint: SelectorNamespaceConstraint,
    ) -> Self {
        Self {
            dom: self.dom,
            native_state: self.native_state,
            environment: self.environment,
            limits: self.limits,
            namespace_constraint,
        }
    }

    pub fn dom(&self) -> &'a D {
        self.dom
    }

    pub fn environment(&self) -> super::SelectorMatchingEnvironment {
        self.environment
    }

    pub fn limits(&self) -> SelectorMatchingLimits {
        self.limits
    }

    pub fn namespace_constraint(&self) -> SelectorNamespaceConstraint {
        self.namespace_constraint
    }
}
