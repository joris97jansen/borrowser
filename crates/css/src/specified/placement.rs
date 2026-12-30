use crate::{
    model::ValueComponent,
    properties::{PropertyId, PropertySpecifiedValueKind},
    values::{BreakBetween, BreakInside, Clear, Float},
};

use super::{
    core::{keyword_value, unsupported_component_error},
    error::{SpecifiedValueParseError, SpecifiedValueParseErrorKind, error},
    value::SpecifiedValue,
};

pub(super) fn parse_placement_keyword(
    property: PropertyId,
    component: &ValueComponent,
) -> Result<SpecifiedValue, SpecifiedValueParseError> {
    let Some(value) = keyword_value(property, component)? else {
        return Err(unsupported_component_error(property, component));
    };
    let span = value.span();
    let unsupported = || error(property, SpecifiedValueParseErrorKind::UnsupportedKeyword);
    let value = match property.metadata().specified_value {
        PropertySpecifiedValueKind::FloatKeyword => {
            let keyword = match value.canonical() {
                "none" => Float::None,
                "left" => Float::Left,
                "right" => Float::Right,
                _ => return Err(unsupported()),
            };
            SpecifiedValue::Float { keyword, span }
        }
        PropertySpecifiedValueKind::ClearKeyword => {
            let keyword = match value.canonical() {
                "none" => Clear::None,
                "left" => Clear::Left,
                "right" => Clear::Right,
                "both" => Clear::Both,
                _ => return Err(unsupported()),
            };
            SpecifiedValue::Clear { keyword, span }
        }
        PropertySpecifiedValueKind::BreakBetweenKeyword => {
            let keyword = match value.canonical() {
                "auto" => BreakBetween::Auto,
                "avoid" => BreakBetween::Avoid,
                "avoid-page" => BreakBetween::AvoidPage,
                "page" => BreakBetween::Page,
                "left" => BreakBetween::Left,
                "right" => BreakBetween::Right,
                "recto" => BreakBetween::Recto,
                "verso" => BreakBetween::Verso,
                "avoid-column" => BreakBetween::AvoidColumn,
                "column" => BreakBetween::Column,
                _ => return Err(unsupported()),
            };
            SpecifiedValue::BreakBetween { keyword, span }
        }
        PropertySpecifiedValueKind::BreakInsideKeyword => {
            let keyword = match value.canonical() {
                "auto" => BreakInside::Auto,
                "avoid" => BreakInside::Avoid,
                "avoid-page" => BreakInside::AvoidPage,
                "avoid-column" => BreakInside::AvoidColumn,
                _ => return Err(unsupported()),
            };
            SpecifiedValue::BreakInside { keyword, span }
        }
        _ => unreachable!("placement parser called for a non-placement value kind"),
    };
    Ok(value)
}
