use crate::{
    PropertyId,
    model::{DeclarationValue, ValueComponent},
    syntax::CssSpan,
    values::{TextDecorationLine, TextDecorationLines, TextDecorationStyle, TextUnderlinePosition},
};

use super::{
    color::parse_color,
    core::{keyword_value, unsupported_component_error},
    error::{SpecifiedValueParseError, SpecifiedValueParseErrorKind, error},
    length::parse_length_percentage,
    parse::is_trivia,
    value::{SpecifiedLengthPercentage, SpecifiedValue},
};

pub(super) fn parse_text_decoration_line(
    property: PropertyId,
    value: &DeclarationValue,
) -> Result<SpecifiedValue, SpecifiedValueParseError> {
    let mut lines = TextDecorationLines::NONE;
    let mut components = value
        .components
        .iter()
        .filter(|component| !is_trivia(component));
    while let Some(component) = components.next() {
        let Some(keyword) = keyword_value(property, component)? else {
            return Err(unsupported_component_error(property, component));
        };
        let line = match keyword.canonical() {
            "none" if lines == TextDecorationLines::NONE && components.next().is_none() => break,
            "none" => {
                return Err(error(
                    property,
                    SpecifiedValueParseErrorKind::UnexpectedComponentCount,
                ));
            }
            "underline" => TextDecorationLine::Underline,
            "overline" => TextDecorationLine::Overline,
            "line-through" => TextDecorationLine::LineThrough,
            "blink" => TextDecorationLine::Blink,
            _ => {
                return Err(error(
                    property,
                    SpecifiedValueParseErrorKind::UnsupportedKeyword,
                ));
            }
        };
        if !lines.insert(line) {
            return Err(error(
                property,
                SpecifiedValueParseErrorKind::UnexpectedComponentCount,
            ));
        }
    }

    Ok(SpecifiedValue::TextDecorationLine {
        lines,
        span: value.span(),
    })
}

pub(super) fn parse_decoration_component(
    property: PropertyId,
    component: &ValueComponent,
) -> Result<SpecifiedValue, SpecifiedValueParseError> {
    let keyword = keyword_value(property, component)?;
    let name = keyword.as_ref().map(|value| value.canonical());
    let unsupported = || error(property, SpecifiedValueParseErrorKind::UnsupportedKeyword);
    let span = component.span();
    Ok(match property {
        PropertyId::TextDecorationColor => SpecifiedValue::TextDecorationColor {
            color: if name == Some("currentcolor") {
                None
            } else {
                Some(parse_color(property, component)?)
            },
            span,
        },
        PropertyId::TextDecorationStyle => SpecifiedValue::TextDecorationStyle {
            keyword: match name {
                Some("solid") => TextDecorationStyle::Solid,
                Some("double") => TextDecorationStyle::Double,
                _ => return Err(unsupported()),
            },
            span,
        },
        PropertyId::TextDecorationThickness => {
            SpecifiedValue::TextDecorationThickness(match name {
                Some("auto") => SpecifiedTextDecorationThickness::Auto { span },
                Some("from-font") => SpecifiedTextDecorationThickness::FromFont { span },
                _ => SpecifiedTextDecorationThickness::LengthPercentage(parse_length_percentage(
                    property, component,
                )?),
            })
        }
        PropertyId::TextUnderlinePosition => SpecifiedValue::TextUnderlinePosition {
            keyword: match name {
                Some("auto") => TextUnderlinePosition::Auto,
                Some("from-font") => TextUnderlinePosition::FromFont,
                Some("under") => TextUnderlinePosition::Under,
                _ => return Err(unsupported()),
            },
            span,
        },
        _ => unreachable!("only decoration value kinds use this parser"),
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpecifiedTextDecorationThickness {
    Auto { span: CssSpan },
    FromFont { span: CssSpan },
    LengthPercentage(SpecifiedLengthPercentage),
}

impl SpecifiedTextDecorationThickness {
    pub fn span(&self) -> CssSpan {
        match self {
            Self::Auto { span } | Self::FromFont { span } => *span,
            Self::LengthPercentage(value) => value.span(),
        }
    }

    fn write_css_text(&self, out: &mut impl std::fmt::Write) -> std::fmt::Result {
        match self {
            Self::Auto { .. } => out.write_str("auto"),
            Self::FromFont { .. } => out.write_str("from-font"),
            Self::LengthPercentage(value) => value.value().write_css_text(out),
        }
    }
}

impl SpecifiedValue {
    pub(crate) fn write_decoration_css_text(
        &self,
        out: &mut impl std::fmt::Write,
    ) -> std::fmt::Result {
        match self {
            Self::TextDecorationLine { lines, .. } => lines.write_css_text(out),
            Self::TextDecorationColor {
                color: Some(color), ..
            } => color.write_css_text(out),
            Self::TextDecorationColor { color: None, .. } => out.write_str("currentcolor"),
            Self::TextDecorationStyle { keyword, .. } => out.write_str(keyword.as_css_keyword()),
            Self::TextDecorationThickness(value) => value.write_css_text(out),
            Self::TextUnderlinePosition { keyword, .. } => out.write_str(keyword.as_css_keyword()),
            _ => unreachable!("only decoration value kinds use this writer"),
        }
    }
}
