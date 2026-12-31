use crate::model::DeclarationValue;
use crate::properties::ShorthandId;
use crate::specified::{
    ShorthandExpansionError, SpecifiedDeclarationValue, SpecifiedPropertyValue,
    SpecifiedValueParseError,
};
use crate::values::CssWideKeywordValue;
use std::fmt::{self, Write};

use super::order::DeclarationOrder;
use super::priority::CascadeImportance;
use super::properties::CascadePropertyId;
use super::serialize::serialize_declaration_value_for_css;
use super::sources::CascadeDeclarationSource;

/// Authored declaration inputs entering the cascade pipeline.
///
/// This module owns the declaration-level property/applicability/value surface
/// preserved from parsing into cascade. It does not own rule aggregation or
/// winner resolution policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CascadeDeclarationProperty {
    Supported(CascadePropertyId),
    InvalidValue(CascadePropertyId),
    InvalidShorthandValue(ShorthandId),
    Unsupported(String),
    Custom(String),
    Invalid,
}

impl CascadeDeclarationProperty {
    pub fn applicability(&self) -> CascadeDeclarationApplicability {
        match self {
            Self::Supported(property) => CascadeDeclarationApplicability::Supported(*property),
            Self::InvalidValue(property) => {
                CascadeDeclarationApplicability::InvalidValue(*property)
            }
            Self::InvalidShorthandValue(shorthand) => {
                CascadeDeclarationApplicability::InvalidShorthandValue(*shorthand)
            }
            Self::Unsupported(_) => CascadeDeclarationApplicability::UnsupportedProperty,
            Self::Custom(_) => CascadeDeclarationApplicability::CustomProperty,
            Self::Invalid => CascadeDeclarationApplicability::InvalidPropertyName,
        }
    }

    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Supported(property) | Self::InvalidValue(property) => Some(property.name()),
            Self::InvalidShorthandValue(shorthand) => Some(shorthand.name()),
            Self::Unsupported(name) | Self::Custom(name) => Some(name.as_str()),
            Self::Invalid => None,
        }
    }

    pub fn supported_property(&self) -> Option<CascadePropertyId> {
        match self {
            Self::Supported(property) => Some(*property),
            Self::InvalidValue(_)
            | Self::InvalidShorthandValue(_)
            | Self::Unsupported(_)
            | Self::Custom(_)
            | Self::Invalid => None,
        }
    }
}

/// Applicability state for one declaration after it has crossed into cascade.
///
/// Only `Supported` declarations generate winner-resolution candidates. The
/// other states remain explicit so filtering stays testable and deterministic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CascadeDeclarationApplicability {
    Supported(CascadePropertyId),
    InvalidValue(CascadePropertyId),
    InvalidShorthandValue(ShorthandId),
    UnsupportedProperty,
    CustomProperty,
    InvalidPropertyName,
}

impl CascadeDeclarationApplicability {
    pub fn supported_property(self) -> Option<CascadePropertyId> {
        match self {
            Self::Supported(property) => Some(property),
            Self::InvalidValue(_)
            | Self::InvalidShorthandValue(_)
            | Self::UnsupportedProperty
            | Self::CustomProperty
            | Self::InvalidPropertyName => None,
        }
    }

    pub fn is_supported(self) -> bool {
        self.supported_property().is_some()
    }
}

/// Engine-owned specified-value surface carried by cascade declarations.
///
/// Supported cascade candidates carry `SpecifiedPropertyValue`, not generic
/// model value blobs. Filtered declarations retain only preserved CSS text for
/// debug output and legacy diagnostics; they cannot become cascade candidates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CascadeSpecifiedValue {
    value: CascadeSpecifiedValueRepr,
}

impl CascadeSpecifiedValue {
    pub fn parse(
        property: CascadePropertyId,
        value: &DeclarationValue,
    ) -> Result<Self, SpecifiedValueParseError> {
        match SpecifiedDeclarationValue::parse(property, value)? {
            SpecifiedDeclarationValue::Property(value) => Ok(Self {
                value: CascadeSpecifiedValueRepr::Parsed(value),
            }),
            SpecifiedDeclarationValue::CssWideKeyword { property, value } => Ok(Self {
                value: CascadeSpecifiedValueRepr::CssWideKeyword(CascadeCssWideSpecifiedValue {
                    property,
                    value,
                }),
            }),
        }
    }

    /// Preserves declaration value text for declarations that are not eligible
    /// to become supported cascade candidates.
    pub fn preserved(value: &DeclarationValue) -> Self {
        Self {
            value: CascadeSpecifiedValueRepr::Preserved(PreservedCascadeSpecifiedValue {
                css_text: serialize_declaration_value_for_css(value)
                    .map(|value| value.trim().to_string()),
            }),
        }
    }

    pub(crate) fn viewport_length(&self) -> Option<&crate::values::CssLengthValue> {
        self.parsed()?.value().viewport_length()
    }

    pub fn parsed(&self) -> Option<&SpecifiedPropertyValue> {
        match &self.value {
            CascadeSpecifiedValueRepr::Parsed(value) => Some(value),
            CascadeSpecifiedValueRepr::CssWideKeyword(_) => None,
            CascadeSpecifiedValueRepr::Preserved(_) => None,
        }
    }

    pub fn css_wide_keyword(&self) -> Option<CssWideKeywordValue> {
        match &self.value {
            CascadeSpecifiedValueRepr::Parsed(_) => None,
            CascadeSpecifiedValueRepr::CssWideKeyword(value) => Some(value.value),
            CascadeSpecifiedValueRepr::Preserved(_) => None,
        }
    }

    pub fn property(&self) -> Option<CascadePropertyId> {
        match &self.value {
            CascadeSpecifiedValueRepr::Parsed(value) => Some(value.property()),
            CascadeSpecifiedValueRepr::CssWideKeyword(value) => Some(value.property),
            CascadeSpecifiedValueRepr::Preserved(_) => None,
        }
    }

    pub fn to_css_text(&self) -> Option<String> {
        match &self.value {
            CascadeSpecifiedValueRepr::Parsed(value) => Some(value.to_css_text()),
            CascadeSpecifiedValueRepr::CssWideKeyword(value) => {
                Some(value.value.to_css_text().to_string())
            }
            CascadeSpecifiedValueRepr::Preserved(value) => value.css_text.clone(),
        }
    }

    pub(crate) fn write_css_text(&self, writer: &mut impl Write) -> Result<bool, fmt::Error> {
        match &self.value {
            CascadeSpecifiedValueRepr::Parsed(value) => {
                write_specified_value(writer, value.value())?;
                Ok(true)
            }
            CascadeSpecifiedValueRepr::CssWideKeyword(value) => {
                writer.write_str(value.value.to_css_text())?;
                Ok(true)
            }
            CascadeSpecifiedValueRepr::Preserved(value) => match value.css_text.as_deref() {
                Some(text) => {
                    writer.write_str(text)?;
                    Ok(true)
                }
                None => Ok(false),
            },
        }
    }

    /// Compares the semantic specified value while deliberately ignoring
    /// parser source spans. This is used only while diagnosing a repeated
    /// candidate identity; distinct authored occurrences normally never take
    /// this branch.
    pub(crate) fn semantically_eq(&self, other: &Self) -> bool {
        self.property() == other.property() && self.to_css_text() == other.to_css_text()
    }
}

fn write_specified_value(
    writer: &mut impl Write,
    value: &crate::specified::SpecifiedValue,
) -> fmt::Result {
    use crate::specified::{
        SpecifiedFontWeight, SpecifiedLengthPercentageOrAuto, SpecifiedLengthPercentageOrNone,
        SpecifiedLineHeight, SpecifiedValue, SpecifiedZIndexValue,
    };
    use crate::values::CssColorSyntax;

    match value {
        SpecifiedValue::BorderStyle(value) => writer.write_str(value.to_css_text()),
        SpecifiedValue::OutlineStyle(value) => writer.write_str(value.to_css_text()),
        SpecifiedValue::TextDecorationLine(value) => writer.write_str(value.to_css_text()),
        SpecifiedValue::FontFamily { families, .. } => families.write_css_text(writer),
        SpecifiedValue::FontWeight(value) => match value {
            SpecifiedFontWeight::Normal { .. } => writer.write_str("normal"),
            SpecifiedFontWeight::Bold { .. } => writer.write_str("bold"),
            SpecifiedFontWeight::Number(value) => writer.write_str(value.repr()),
        },
        SpecifiedValue::LineHeight(value) => match value {
            SpecifiedLineHeight::Normal { .. } => writer.write_str("normal"),
            SpecifiedLineHeight::Number(value) => writer.write_str(value.repr()),
            SpecifiedLineHeight::LengthPercentage(value) => {
                write_length_percentage(writer, value.value())
            }
        },
        SpecifiedValue::FontStyle { keyword, .. } => writer.write_str(keyword.as_css_keyword()),
        SpecifiedValue::OverflowWrap { keyword, .. } => writer.write_str(keyword.as_css_keyword()),
        SpecifiedValue::TextAlign { keyword, .. } => writer.write_str(keyword.as_css_keyword()),
        SpecifiedValue::TextTransform { keyword, .. } => writer.write_str(keyword.as_css_keyword()),
        SpecifiedValue::WhiteSpace { keyword, .. } => writer.write_str(keyword.as_css_keyword()),
        SpecifiedValue::WordBreak { keyword, .. } => writer.write_str(keyword.as_css_keyword()),
        SpecifiedValue::Color(value) => match value.syntax() {
            CssColorSyntax::Keyword(keyword) => writer.write_str(keyword.as_css_keyword()),
            CssColorSyntax::Hex(hex) => {
                writer.write_char('#')?;
                writer.write_str(hex.digits())
            }
        },
        SpecifiedValue::Display(value) => writer.write_str(value.to_css_text()),
        SpecifiedValue::Overflow(value) => writer.write_str(value.to_css_text()),
        SpecifiedValue::Position(value) => writer.write_str(value.to_css_text()),
        SpecifiedValue::Float { keyword, .. } => writer.write_str(keyword.as_css_keyword()),
        SpecifiedValue::Clear { keyword, .. } => writer.write_str(keyword.as_css_keyword()),
        SpecifiedValue::BreakBetween { keyword, .. } => writer.write_str(keyword.as_css_keyword()),
        SpecifiedValue::BreakInside { keyword, .. } => writer.write_str(keyword.as_css_keyword()),
        SpecifiedValue::ZIndex(value) => match value.value() {
            SpecifiedZIndexValue::Auto { .. } => writer.write_str("auto"),
            SpecifiedZIndexValue::Integer(value) => writer.write_str(value.to_css_text()),
        },
        SpecifiedValue::Length(value) => {
            writer.write_str(value.number())?;
            writer.write_str(value.unit().suffix())
        }
        SpecifiedValue::LengthPercentageOrAuto(value) => match value {
            SpecifiedLengthPercentageOrAuto::LengthPercentage(value) => {
                write_length_percentage(writer, value.value())
            }
            SpecifiedLengthPercentageOrAuto::Auto { .. } => writer.write_str("auto"),
        },
        SpecifiedValue::LengthPercentageOrNone(value) => match value {
            SpecifiedLengthPercentageOrNone::LengthPercentage(value) => {
                write_length_percentage(writer, value.value())
            }
            SpecifiedLengthPercentageOrNone::None { .. } => writer.write_str("none"),
        },
    }
}

fn write_length_percentage(
    writer: &mut impl Write,
    value: &crate::values::CssLengthPercentageValue,
) -> fmt::Result {
    use crate::values::CssLengthPercentageValue;

    match value {
        CssLengthPercentageValue::Length(value) => {
            writer.write_str(value.number())?;
            writer.write_str(value.unit().suffix())
        }
        CssLengthPercentageValue::Percentage(value) => {
            writer.write_str(value.number())?;
            writer.write_char('%')
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum CascadeSpecifiedValueRepr {
    Parsed(SpecifiedPropertyValue),
    CssWideKeyword(CascadeCssWideSpecifiedValue),
    Preserved(PreservedCascadeSpecifiedValue),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CascadeCssWideSpecifiedValue {
    property: CascadePropertyId,
    value: CssWideKeywordValue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PreservedCascadeSpecifiedValue {
    css_text: Option<String>,
}

/// One declaration attached to a matched cascade rule input.
///
/// This preserves source order, declaration-level importance, applicability
/// state, the structured property-name surface, and the authored value without
/// yet collapsing into a winner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CascadeDeclarationInput {
    source: CascadeDeclarationSource,
    declaration_order: DeclarationOrder,
    importance: CascadeImportance,
    property: CascadeDeclarationProperty,
    value: CascadeSpecifiedValue,
    expansion_order: u16,
    invalid_value_error: Option<SpecifiedValueParseError>,
    invalid_shorthand_error: Option<ShorthandExpansionError>,
}

impl CascadeDeclarationInput {
    pub fn supported(
        source: CascadeDeclarationSource,
        declaration_order: impl Into<DeclarationOrder>,
        importance: CascadeImportance,
        property: CascadePropertyId,
        value: CascadeSpecifiedValue,
    ) -> Self {
        Self::supported_with_expansion_order(
            source,
            declaration_order,
            0,
            importance,
            property,
            value,
        )
    }

    pub fn supported_with_expansion_order(
        source: CascadeDeclarationSource,
        declaration_order: impl Into<DeclarationOrder>,
        expansion_order: u16,
        importance: CascadeImportance,
        property: CascadePropertyId,
        value: CascadeSpecifiedValue,
    ) -> Self {
        let declaration_order = declaration_order.into();
        assert_eq!(
            value.property(),
            Some(property),
            "supported cascade declaration '{}' must carry a parsed specified value for the same property",
            property.name()
        );
        Self {
            source,
            declaration_order,
            importance,
            property: CascadeDeclarationProperty::Supported(property),
            value,
            expansion_order,
            invalid_value_error: None,
            invalid_shorthand_error: None,
        }
    }

    pub fn invalid_value(
        source: CascadeDeclarationSource,
        declaration_order: impl Into<DeclarationOrder>,
        importance: CascadeImportance,
        property: CascadePropertyId,
        error: SpecifiedValueParseError,
        value: CascadeSpecifiedValue,
    ) -> Self {
        let declaration_order = declaration_order.into();
        assert_eq!(
            error.property(),
            property,
            "invalid-value cascade declaration error must describe the same property"
        );
        assert!(
            value.parsed().is_none(),
            "invalid-value cascade declaration '{}' must preserve rejected text, not carry a parsed specified value",
            property.name()
        );
        Self {
            source,
            declaration_order,
            importance,
            property: CascadeDeclarationProperty::InvalidValue(property),
            value,
            expansion_order: 0,
            invalid_value_error: Some(error),
            invalid_shorthand_error: None,
        }
    }

    pub fn invalid_shorthand_value(
        source: CascadeDeclarationSource,
        declaration_order: impl Into<DeclarationOrder>,
        importance: CascadeImportance,
        shorthand: ShorthandId,
        error: ShorthandExpansionError,
        value: CascadeSpecifiedValue,
    ) -> Self {
        let declaration_order = declaration_order.into();
        assert_eq!(
            error.shorthand(),
            shorthand,
            "invalid-shorthand cascade declaration error must describe the same shorthand"
        );
        assert!(
            value.parsed().is_none(),
            "invalid-shorthand cascade declaration '{}' must preserve rejected text, not carry a parsed specified value",
            shorthand.name()
        );
        Self {
            source,
            declaration_order,
            importance,
            property: CascadeDeclarationProperty::InvalidShorthandValue(shorthand),
            value,
            expansion_order: 0,
            invalid_value_error: None,
            invalid_shorthand_error: Some(error),
        }
    }

    pub fn unsupported_property(
        source: CascadeDeclarationSource,
        declaration_order: impl Into<DeclarationOrder>,
        importance: CascadeImportance,
        property_name: impl Into<String>,
        value: CascadeSpecifiedValue,
    ) -> Self {
        let declaration_order = declaration_order.into();
        assert_preserved_filtered_value("unsupported-property", &value);
        Self {
            source,
            declaration_order,
            importance,
            property: CascadeDeclarationProperty::Unsupported(property_name.into()),
            value,
            expansion_order: 0,
            invalid_value_error: None,
            invalid_shorthand_error: None,
        }
    }

    pub fn custom_property(
        source: CascadeDeclarationSource,
        declaration_order: impl Into<DeclarationOrder>,
        importance: CascadeImportance,
        property_name: impl Into<String>,
        value: CascadeSpecifiedValue,
    ) -> Self {
        let declaration_order = declaration_order.into();
        assert_preserved_filtered_value("custom-property", &value);
        Self {
            source,
            declaration_order,
            importance,
            property: CascadeDeclarationProperty::Custom(property_name.into()),
            value,
            expansion_order: 0,
            invalid_value_error: None,
            invalid_shorthand_error: None,
        }
    }

    pub fn invalid_property_name(
        source: CascadeDeclarationSource,
        declaration_order: impl Into<DeclarationOrder>,
        importance: CascadeImportance,
        value: CascadeSpecifiedValue,
    ) -> Self {
        let declaration_order = declaration_order.into();
        assert_preserved_filtered_value("invalid-property-name", &value);
        Self {
            source,
            declaration_order,
            importance,
            property: CascadeDeclarationProperty::Invalid,
            value,
            expansion_order: 0,
            invalid_value_error: None,
            invalid_shorthand_error: None,
        }
    }

    pub fn source(&self) -> CascadeDeclarationSource {
        self.source
    }

    pub fn declaration_order(&self) -> DeclarationOrder {
        self.declaration_order
    }

    /// Deterministic order among longhands emitted by one shorthand.
    ///
    /// This is a debug/source-order fact only. Cascade precedence continues to
    /// use authored declaration order, not shorthand expansion order.
    pub fn expansion_order(&self) -> u16 {
        self.expansion_order
    }

    pub fn importance(&self) -> CascadeImportance {
        self.importance
    }

    pub fn property(&self) -> &CascadeDeclarationProperty {
        &self.property
    }

    pub fn property_name(&self) -> Option<&str> {
        self.property.name()
    }

    pub fn applicability(&self) -> CascadeDeclarationApplicability {
        self.property.applicability()
    }

    pub fn value(&self) -> &CascadeSpecifiedValue {
        &self.value
    }

    pub fn invalid_value_error(&self) -> Option<&SpecifiedValueParseError> {
        self.invalid_value_error.as_ref()
    }

    pub fn invalid_shorthand_error(&self) -> Option<&ShorthandExpansionError> {
        self.invalid_shorthand_error.as_ref()
    }
}

fn assert_preserved_filtered_value(label: &str, value: &CascadeSpecifiedValue) {
    assert!(
        value.parsed().is_none(),
        "{label} cascade declarations must preserve debug text, not carry parsed specified values"
    );
}
