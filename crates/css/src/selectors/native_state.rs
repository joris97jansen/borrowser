use crate::syntax::CssSpan;
use html::internal::Id;

use super::specificity::Specificity;

/// Facts sampled from the committed document and its live input state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NativeSelectorState {
    pub disabled: Option<bool>,
    pub required: Option<bool>,
    pub checked_or_selected: bool,
    pub focused: bool,
    pub mutable_text: bool,
    pub showing_placeholder: bool,
    pub valid: Option<bool>,
}

pub trait NativeSelectorStateProvider: std::fmt::Debug {
    fn native_selector_state(&self, node: Id) -> NativeSelectorState;

    /// Providers may evaluate just the facts needed for this pseudo-class.
    fn native_selector_state_for(
        &self,
        node: Id,
        _class: NativeStatePseudoClass,
    ) -> NativeSelectorState {
        self.native_selector_state(node)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeStatePseudoClass {
    Checked,
    Disabled,
    Enabled,
    Focus,
    Required,
    Optional,
    Valid,
    Invalid,
    PlaceholderShown,
    ReadOnly,
    ReadWrite,
}

impl NativeStatePseudoClass {
    const ALL: [Self; 11] = [
        Self::Checked,
        Self::Disabled,
        Self::Enabled,
        Self::Focus,
        Self::Required,
        Self::Optional,
        Self::Valid,
        Self::Invalid,
        Self::PlaceholderShown,
        Self::ReadOnly,
        Self::ReadWrite,
    ];

    pub const fn css_keyword(self) -> &'static str {
        match self {
            Self::Checked => "checked",
            Self::Disabled => "disabled",
            Self::Enabled => "enabled",
            Self::Focus => "focus",
            Self::Required => "required",
            Self::Optional => "optional",
            Self::Valid => "valid",
            Self::Invalid => "invalid",
            Self::PlaceholderShown => "placeholder-shown",
            Self::ReadOnly => "read-only",
            Self::ReadWrite => "read-write",
        }
    }

    pub(crate) fn from_css_keyword(keyword: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|class| class.css_keyword().eq_ignore_ascii_case(keyword))
    }

    pub(crate) const fn depends_on_live_state(self) -> bool {
        matches!(
            self,
            Self::Checked | Self::Focus | Self::Valid | Self::Invalid | Self::PlaceholderShown
        )
    }

    fn matches(self, state: NativeSelectorState) -> bool {
        match self {
            Self::Checked => state.checked_or_selected,
            Self::Disabled => state.disabled == Some(true),
            Self::Enabled => state.disabled == Some(false),
            Self::Focus => state.focused,
            Self::Required => state.required == Some(true),
            Self::Optional => state.required == Some(false),
            Self::Valid => state.valid == Some(true),
            Self::Invalid => state.valid == Some(false),
            Self::PlaceholderShown => state.showing_placeholder,
            Self::ReadOnly => !state.mutable_text,
            Self::ReadWrite => state.mutable_text,
        }
    }
}

impl NativeSelectorState {
    /// CSS-owned match results in stable keyword order for internal diagnostics.
    pub fn matching_pseudo_classes(self) -> impl Iterator<Item = &'static str> {
        NativeStatePseudoClass::ALL
            .into_iter()
            .filter(move |class| class.matches(self))
            .map(NativeStatePseudoClass::css_keyword)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeStatePseudoClassSelector {
    span: CssSpan,
    class: NativeStatePseudoClass,
}

impl NativeStatePseudoClassSelector {
    pub(crate) const fn new(span: CssSpan, class: NativeStatePseudoClass) -> Self {
        Self { span, class }
    }

    pub const fn span(&self) -> CssSpan {
        self.span
    }

    pub const fn specificity(&self) -> Specificity {
        Specificity::B
    }

    pub const fn pseudo_class(&self) -> NativeStatePseudoClass {
        self.class
    }

    pub(crate) fn matches(&self, state: NativeSelectorState) -> bool {
        self.class.matches(state)
    }
}
