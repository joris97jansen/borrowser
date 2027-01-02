use crate::{PropertyId, model::ValueComponent, syntax::CssSpan, values::BorderStyle};

use super::{
    core::{keyword_value, unsupported_component_error},
    error::{SpecifiedValueParseError, SpecifiedValueParseErrorKind, error},
    length::parse_length,
    value::{SpecifiedBorderStyle, SpecifiedBorderStyleKeyword, SpecifiedLength},
};

pub(super) fn parse_border_style(
    property: PropertyId,
    component: &ValueComponent,
) -> Result<SpecifiedBorderStyle, SpecifiedValueParseError> {
    let Some(keyword) = keyword_value(property, component)? else {
        return Err(unsupported_component_error(property, component));
    };

    let style_keyword = BorderStyle::from_css_keyword(keyword.canonical())
        .ok_or_else(|| error(property, SpecifiedValueParseErrorKind::UnsupportedKeyword))?;

    Ok(SpecifiedBorderStyle {
        span: keyword.span(),
        keyword: style_keyword,
    })
}

impl SpecifiedBorderStyle {
    pub fn span(&self) -> CssSpan {
        self.span
    }

    pub fn keyword(&self) -> SpecifiedBorderStyleKeyword {
        self.keyword
    }

    pub fn to_css_text(&self) -> &'static str {
        self.keyword.as_css_keyword()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderWidthKeyword {
    Thin,
    Medium,
    Thick,
}

impl BorderWidthKeyword {
    pub(crate) fn px(self) -> f32 {
        match self {
            Self::Thin => 1.0,
            Self::Medium => 3.0,
            Self::Thick => 5.0,
        }
    }

    fn as_css_keyword(self) -> &'static str {
        match self {
            Self::Thin => "thin",
            Self::Medium => "medium",
            Self::Thick => "thick",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpecifiedBorderWidth {
    Keyword {
        value: BorderWidthKeyword,
        span: CssSpan,
    },
    Length(SpecifiedLength),
}

impl SpecifiedBorderWidth {
    pub fn span(&self) -> CssSpan {
        match self {
            Self::Keyword { span, .. } => *span,
            Self::Length(length) => length.span(),
        }
    }

    pub fn to_css_text(&self) -> String {
        match self {
            Self::Keyword { value, .. } => value.as_css_keyword().into(),
            Self::Length(length) => length.to_css_text(),
        }
    }
}

pub(super) fn parse_border_width(
    property: PropertyId,
    component: &ValueComponent,
) -> Result<SpecifiedBorderWidth, SpecifiedValueParseError> {
    let Some(keyword) = keyword_value(property, component)? else {
        let length = parse_length(property, component)?;
        let value = length.value();
        if !value.unit().is_viewport() && value.numeric_value() > f64::from(f32::MAX) {
            return Err(error(
                property,
                SpecifiedValueParseErrorKind::NumberOutOfRange,
            ));
        }
        return Ok(SpecifiedBorderWidth::Length(length));
    };
    let value = match keyword.canonical() {
        "thin" => BorderWidthKeyword::Thin,
        "medium" => BorderWidthKeyword::Medium,
        "thick" => BorderWidthKeyword::Thick,
        _ => {
            return Err(error(
                property,
                SpecifiedValueParseErrorKind::UnsupportedKeyword,
            ));
        }
    };
    Ok(SpecifiedBorderWidth::Keyword {
        value,
        span: keyword.span(),
    })
}
