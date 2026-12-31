use crate::{model::DeclarationValue, properties::PropertyId, values::Display};

use super::{
    core::{keyword_value, unsupported_component_error},
    error::{SpecifiedValueParseError, SpecifiedValueParseErrorKind, error},
    parse::is_trivia,
    value::SpecifiedDisplay,
};

pub(super) fn parse_display(
    property: PropertyId,
    value: &DeclarationValue,
) -> Result<SpecifiedDisplay, SpecifiedValueParseError> {
    let count = || {
        error(
            property,
            SpecifiedValueParseErrorKind::UnexpectedComponentCount,
        )
    };
    let mut components = value
        .components
        .iter()
        .filter(|component| !is_trivia(component));
    let first = components
        .next()
        .ok_or_else(|| error(property, SpecifiedValueParseErrorKind::EmptyValue))?;
    let keyword = if let Some(second) = components.next() {
        if components.next().is_some() {
            return Err(count());
        }
        let first = keyword_value(property, first)?.ok_or_else(count)?;
        let second = keyword_value(property, second)?.ok_or_else(count)?;
        match (first.canonical(), second.canonical()) {
            ("block", "flex") | ("flex", "block") => Display::Flex,
            ("inline", "flex") | ("flex", "inline") => Display::InlineFlex,
            ("block", "grid") | ("grid", "block") => Display::Grid,
            ("inline", "grid") | ("grid", "inline") => Display::InlineGrid,
            ("block", "table") | ("table", "block") => Display::Table,
            ("inline", "table") | ("table", "inline") => Display::InlineTable,
            _ => return Err(count()),
        }
    } else {
        let first = keyword_value(property, first)?
            .ok_or_else(|| unsupported_component_error(property, first))?;
        Display::from_keyword(first.canonical()).ok_or_else(|| {
            error(
                property,
                SpecifiedValueParseErrorKind::UnsupportedDisplayKeyword,
            )
        })?
    };
    Ok(SpecifiedDisplay {
        span: value.span(),
        keyword,
    })
}
