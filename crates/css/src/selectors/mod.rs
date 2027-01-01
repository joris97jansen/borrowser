//! Engine-facing CSS selector subsystem.
//!
//! This module defines the selector intermediate representation (IR),
//! specificity model, invalid/unsupported selector result contract, stable
//! snapshot serializers from Milestone P, and the selector-matching contract
//! introduced by Milestone Q.
//!
//! Architectural boundary:
//! - `css::syntax` owns tokenization, generic component-value parsing, and
//!   malformed stylesheet recovery
//! - `css::selectors` owns selector-specific structure, specificity, the
//!   distinction between parsed/invalid/unsupported selector results, and the
//!   DOM-facing contract used by selector matching
//! - `css::cascade` and later matching code consume selector IR; they do not
//!   reparse selector source text
//!
//! Selector IR remains separate from cascade winner resolution and computed
//! style generation.

mod attribute;
mod complex;
mod diagnostics;
#[cfg(any(test, feature = "css-fuzzing"))]
pub mod fuzz;
pub mod matching;
mod native_state;
mod parse_result;
mod parser;
mod pseudo;
pub use native_state::{
    NativeSelectorState, NativeSelectorStateProvider, NativeStatePseudoClass,
    NativeStatePseudoClassSelector,
};
mod serialize;
mod simple;
mod specificity;

#[cfg(test)]
mod tests;

mod validation;
mod values;

pub(crate) use diagnostics::{SelectorDiagnosticClass, SelectorDiagnosticLevel};
pub(crate) use matching::BoundedSelectorDomConstructionError;

pub(crate) use self::serialize::write_selector_parse_result_snapshot_body;
pub use self::serialize::{
    serialize_selector_list_for_snapshot, serialize_selector_parse_result_for_snapshot,
};

// Parse-result contract
pub use parse_result::{
    InvalidSelectorList, InvalidSelectorReason, SelectorList, SelectorListParseResult,
    UnsupportedSelectorFeature, UnsupportedSelectorHandling, UnsupportedSelectorList,
};

// Selector IR
pub use attribute::{
    AttributeExistsSelector, AttributeMatchSelector, AttributeMatcher, AttributeSelector,
    AttributeValue,
};
pub use complex::{Combinator, CombinedSelector, ComplexSelector, CompoundSelector};
pub use pseudo::{TreeStructuralPseudoClass, TreeStructuralPseudoClassSelector};
pub use simple::{
    ClassSelector, IdSelector, NamedTypeSelector, SubclassSelector, TypeSelector, UniversalSelector,
};
pub use specificity::Specificity;
pub use validation::SelectorStructureError;
pub use values::{SelectorIdent, SelectorString};

// Matching contract
pub use matching::{
    AncestorElements, ElementChildren, MatchedSelector, NextSiblingElements,
    PreviousSiblingElements, SelectorDomAttribute, SelectorDomBuildError, SelectorDomBuildStorage,
    SelectorDomElementId, SelectorDomElementIter, SelectorDomIndex, SelectorDomNodeKind,
    SelectorListMatchBuilder, SelectorListMatchOutcome, SelectorMatchDom, SelectorMatchability,
    SelectorMatchingContext, SelectorMatchingEnvironment, SelectorMatchingLimitError,
    SelectorMatchingLimits, SelectorNamespaceConstraint,
};

pub use parser::{parse_selector_list, parse_selector_list_with_limits};
