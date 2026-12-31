use crate::{
    PropertyId,
    model::{ValueComponent, ValueSymbol, ValueToken},
    syntax::CssSpan,
    values::{
        CssLengthPercentageValue, CssNumberValue, CssWideKeyword, FontFamily, FontFamilyList,
        FontStyle, FontWeight, GenericFontFamily, OverflowWrap, TextAlign, TextTransform,
        VerticalAlign, WhiteSpace, WordBreak,
    },
};

use super::{
    core::{decode_text, keyword_value, number_value, unsupported_component_error},
    error::{SpecifiedValueParseError, SpecifiedValueParseErrorKind, error},
    length::parse_length_percentage,
    value::{SpecifiedLengthPercentage, SpecifiedValue},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpecifiedFontWeight {
    Normal { span: CssSpan },
    Bold { span: CssSpan },
    Number(CssNumberValue),
}

impl SpecifiedFontWeight {
    pub fn span(&self) -> CssSpan {
        match self {
            Self::Normal { span } | Self::Bold { span } => *span,
            Self::Number(value) => value.span(),
        }
    }

    pub(super) fn to_css_text(&self) -> String {
        match self {
            Self::Normal { .. } => "normal".to_owned(),
            Self::Bold { .. } => "bold".to_owned(),
            Self::Number(value) => value.repr().to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpecifiedLineHeight {
    Normal { span: CssSpan },
    Number(CssNumberValue),
    LengthPercentage(SpecifiedLengthPercentage),
}

impl SpecifiedLineHeight {
    pub fn span(&self) -> CssSpan {
        match self {
            Self::Normal { span } => *span,
            Self::Number(value) => value.span(),
            Self::LengthPercentage(value) => value.span(),
        }
    }

    pub(super) fn to_css_text(&self) -> String {
        match self {
            Self::Normal { .. } => "normal".to_owned(),
            Self::Number(value) => value.repr().to_owned(),
            Self::LengthPercentage(value) => value.to_css_text(),
        }
    }
}

pub(super) fn parse_font_family(
    property: PropertyId,
    components: &[ValueComponent],
) -> Result<FontFamilyList, SpecifiedValueParseError> {
    let families = components
        .split(|component| {
            matches!(
                component,
                ValueComponent::Token(ValueToken::Symbol {
                    kind: ValueSymbol::Comma,
                    ..
                })
            )
        })
        .map(|components| parse_family_name(property, components))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(FontFamilyList::from_families(families))
}

fn parse_family_name(
    property: PropertyId,
    components: &[ValueComponent],
) -> Result<FontFamily, SpecifiedValueParseError> {
    let mut tokens = components
        .iter()
        .filter(|component| !super::parse::is_trivia(component));
    let first = tokens
        .next()
        .ok_or_else(|| error(property, SpecifiedValueParseErrorKind::EmptyValue))?;
    if let ValueComponent::Token(ValueToken::String { text, .. }) = first {
        if tokens.next().is_some() {
            return Err(error(
                property,
                SpecifiedValueParseErrorKind::UnexpectedComponentCount,
            ));
        }
        return Ok(FontFamily::Named(decode_text(property, text, true)?));
    }

    let mut name = String::new();
    for component in std::iter::once(first).chain(tokens) {
        let ValueComponent::Token(ValueToken::Ident { text, .. }) = component else {
            return Err(unsupported_component_error(property, component));
        };
        let word = decode_text(property, text, false)?;
        let canonical = word.to_ascii_lowercase();
        if CssWideKeyword::from_canonical(&canonical).is_some() || canonical == "default" {
            return Err(error(
                property,
                SpecifiedValueParseErrorKind::UnsupportedKeyword,
            ));
        }

        if !name.is_empty() {
            name.push(' ');
        }
        name.push_str(&word);
    }

    let generic = GenericFontFamily::from_css_keyword(&name.to_ascii_lowercase());
    Ok(generic.map_or(FontFamily::Named(name), FontFamily::Generic))
}

pub(super) fn parse_font_weight(
    property: PropertyId,
    component: &ValueComponent,
) -> Result<SpecifiedFontWeight, SpecifiedValueParseError> {
    if let Some(number) = number_value(property, component)? {
        return FontWeight::from_number(number.numeric_value())
            .map(|_| SpecifiedFontWeight::Number(number))
            .ok_or_else(|| error(property, SpecifiedValueParseErrorKind::NumberOutOfRange));
    }

    match keyword_value(property, component)?
        .as_ref()
        .map(|value| value.canonical())
    {
        Some("normal") => Ok(SpecifiedFontWeight::Normal {
            span: component.span(),
        }),
        Some("bold") => Ok(SpecifiedFontWeight::Bold {
            span: component.span(),
        }),
        Some(_) => Err(error(
            property,
            SpecifiedValueParseErrorKind::UnsupportedKeyword,
        )),
        None => Err(unsupported_component_error(property, component)),
    }
}

pub(super) fn parse_line_height(
    property: PropertyId,
    component: &ValueComponent,
) -> Result<SpecifiedLineHeight, SpecifiedValueParseError> {
    if let Some(number) = number_value(property, component)? {
        let value = number.numeric_value();
        if !(0.0..=f64::from(f32::MAX)).contains(&value) {
            return Err(error(
                property,
                SpecifiedValueParseErrorKind::NumberOutOfRange,
            ));
        }
        return Ok(SpecifiedLineHeight::Number(number));
    }

    if let Some(keyword) = keyword_value(property, component)? {
        return match keyword.canonical() {
            "normal" => Ok(SpecifiedLineHeight::Normal {
                span: component.span(),
            }),
            _ => Err(error(
                property,
                SpecifiedValueParseErrorKind::UnsupportedKeyword,
            )),
        };
    }

    let value = parse_length_percentage(property, component)?;
    let scalar = match value.value() {
        CssLengthPercentageValue::Length(length) => length.numeric_value(),
        CssLengthPercentageValue::Percentage(percentage) => percentage.numeric_value(),
    };
    if scalar > f64::from(f32::MAX) {
        return Err(error(
            property,
            SpecifiedValueParseErrorKind::NumberOutOfRange,
        ));
    }
    Ok(SpecifiedLineHeight::LengthPercentage(value))
}

pub(super) fn parse_typography_keyword(
    property: PropertyId,
    component: &ValueComponent,
) -> Result<SpecifiedValue, SpecifiedValueParseError> {
    let keyword = keyword_value(property, component)?
        .ok_or_else(|| unsupported_component_error(property, component))?;
    let span = keyword.span();
    let value = keyword.canonical();
    let specified = match property {
        PropertyId::FontStyle => FontStyle::from_css_keyword(value)
            .map(|keyword| SpecifiedValue::FontStyle { keyword, span }),
        PropertyId::OverflowWrap => OverflowWrap::from_css_keyword(value)
            .map(|keyword| SpecifiedValue::OverflowWrap { keyword, span }),
        PropertyId::TextAlign => TextAlign::from_css_keyword(value)
            .map(|keyword| SpecifiedValue::TextAlign { keyword, span }),
        PropertyId::VerticalAlign => VerticalAlign::from_css_keyword(value)
            .map(|keyword| SpecifiedValue::VerticalAlign { keyword, span }),
        PropertyId::TextTransform => TextTransform::from_css_keyword(value)
            .map(|keyword| SpecifiedValue::TextTransform { keyword, span }),
        PropertyId::WhiteSpace => WhiteSpace::from_css_keyword(value)
            .map(|keyword| SpecifiedValue::WhiteSpace { keyword, span }),
        PropertyId::WordBreak => WordBreak::from_css_keyword(value)
            .map(|keyword| SpecifiedValue::WordBreak { keyword, span }),
        _ => unreachable!("typography keyword dispatched for another property"),
    };
    specified.ok_or_else(|| error(property, SpecifiedValueParseErrorKind::UnsupportedKeyword))
}
