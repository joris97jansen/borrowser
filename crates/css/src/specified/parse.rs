use crate::{
    model::{DeclarationValue, ValueComponent, ValueToken},
    properties::{PropertyId, PropertySpecifiedValueKind},
};

use super::{
    advanced_layout::parse_advanced_layout,
    border::{parse_border_style, parse_border_width},
    color::parse_color,
    css_wide::parse_supported_css_wide_keyword,
    display::parse_display,
    error::{SpecifiedValueParseError, SpecifiedValueParseErrorKind, error},
    length::{parse_length, parse_length_percentage_or_auto, parse_length_percentage_or_none},
    outline::parse_outline_style,
    overflow::parse_overflow,
    placement::parse_placement_keyword,
    position::parse_position,
    text_decoration::{parse_decoration_component, parse_text_decoration_line},
    typography::{
        parse_font_family, parse_font_weight, parse_line_height, parse_typography_keyword,
    },
    value::{SpecifiedDeclarationValue, SpecifiedPropertyValue, SpecifiedValue},
    visual::parse_visual,
    z_index::parse_z_index,
};

/// Parses one model-layer declaration value into a declaration-level specified
/// value, including CSS-wide keywords.
pub fn parse_specified_declaration_value(
    property: PropertyId,
    value: &DeclarationValue,
) -> Result<SpecifiedDeclarationValue, SpecifiedValueParseError> {
    parse_specified_declaration_value_with_limits(property, value, &SpecifiedValueLimits::default())
}

pub fn parse_specified_declaration_value_with_limits(
    property: PropertyId,
    value: &DeclarationValue,
    limits: &SpecifiedValueLimits,
) -> Result<SpecifiedDeclarationValue, SpecifiedValueParseError> {
    let component = sole_non_trivia_component(property, value, limits)?;
    if let Some(component) = component
        && let Some(value) = parse_supported_css_wide_keyword(property, component)?
    {
        return Ok(SpecifiedDeclarationValue::CssWideKeyword { property, value });
    }

    parse_property_components(property, value, component).map(SpecifiedDeclarationValue::Property)
}

/// Parses one model-layer declaration value into a property-aware specified
/// value.
pub fn parse_specified_value(
    property: PropertyId,
    value: &DeclarationValue,
) -> Result<SpecifiedPropertyValue, SpecifiedValueParseError> {
    parse_specified_value_with_limits(property, value, &SpecifiedValueLimits::default())
}

pub fn parse_specified_value_with_limits(
    property: PropertyId,
    value: &DeclarationValue,
    limits: &SpecifiedValueLimits,
) -> Result<SpecifiedPropertyValue, SpecifiedValueParseError> {
    let component = sole_non_trivia_component(property, value, limits)?;
    parse_property_components(property, value, component)
}

fn parse_property_components(
    property: PropertyId,
    value: &DeclarationValue,
    component: Option<&ValueComponent>,
) -> Result<SpecifiedPropertyValue, SpecifiedValueParseError> {
    let kind = property.metadata().specified_value;
    let specified = if let PropertySpecifiedValueKind::AdvancedLayout(advanced) = kind {
        let components = value
            .components
            .iter()
            .filter(|component| !is_trivia(component))
            .collect::<Vec<_>>();
        SpecifiedValue::AdvancedLayout {
            value: std::sync::Arc::new(parse_advanced_layout(property, advanced, &components)?),
            span: value.span(),
        }
    } else if let PropertySpecifiedValueKind::Visual(visual) = kind {
        let components = value
            .components
            .iter()
            .filter(|component| !is_trivia(component))
            .collect::<Vec<_>>();
        SpecifiedValue::Visual {
            value: std::sync::Arc::new(parse_visual(property, visual, &components)?),
            span: value.span(),
        }
    } else if kind == PropertySpecifiedValueKind::TextDecorationLineKeyword {
        parse_text_decoration_line(property, value)?
    } else if kind == PropertySpecifiedValueKind::DisplayKeyword {
        SpecifiedValue::Display(parse_display(property, value)?)
    } else if kind == PropertySpecifiedValueKind::FontFamily {
        SpecifiedValue::FontFamily {
            families: parse_font_family(property, &value.components)?,
            span: value.span(),
        }
    } else {
        let component = component.expect("list-valued properties are parsed separately");
        parse_specified_value_component(property, kind, component)?
    };
    debug_assert_eq!(specified.kind(), kind);
    Ok(SpecifiedPropertyValue {
        property,
        value: specified,
    })
}

fn parse_specified_value_component(
    property: PropertyId,
    kind: PropertySpecifiedValueKind,
    component: &ValueComponent,
) -> Result<SpecifiedValue, SpecifiedValueParseError> {
    let specified = match kind {
        PropertySpecifiedValueKind::BorderStyleKeyword => {
            SpecifiedValue::BorderStyle(parse_border_style(property, component)?)
        }
        PropertySpecifiedValueKind::OutlineStyleKeyword => {
            SpecifiedValue::OutlineStyle(parse_outline_style(property, component)?)
        }
        PropertySpecifiedValueKind::TextDecorationColor
        | PropertySpecifiedValueKind::TextDecorationStyle
        | PropertySpecifiedValueKind::TextDecorationThickness
        | PropertySpecifiedValueKind::TextUnderlinePosition => {
            parse_decoration_component(property, component)?
        }
        PropertySpecifiedValueKind::TextDecorationLineKeyword
        | PropertySpecifiedValueKind::FontFamily
        | PropertySpecifiedValueKind::AdvancedLayout(_)
        | PropertySpecifiedValueKind::Visual(_)
        | PropertySpecifiedValueKind::DisplayKeyword => unreachable!("parsed as a component list"),
        PropertySpecifiedValueKind::FontWeight => {
            SpecifiedValue::FontWeight(parse_font_weight(property, component)?)
        }
        PropertySpecifiedValueKind::LineHeight => {
            SpecifiedValue::LineHeight(parse_line_height(property, component)?)
        }
        PropertySpecifiedValueKind::FontStyle
        | PropertySpecifiedValueKind::OverflowWrap
        | PropertySpecifiedValueKind::TextAlign
        | PropertySpecifiedValueKind::VerticalAlign
        | PropertySpecifiedValueKind::TextTransform
        | PropertySpecifiedValueKind::WhiteSpace
        | PropertySpecifiedValueKind::WordBreak => parse_typography_keyword(property, component)?,
        PropertySpecifiedValueKind::Color => {
            if super::core::keyword_value(property, component)?
                .is_some_and(|keyword| keyword.canonical() == "currentcolor")
            {
                SpecifiedValue::CurrentColor {
                    span: component.span(),
                }
            } else {
                SpecifiedValue::Color(parse_color(property, component)?)
            }
        }
        PropertySpecifiedValueKind::BorderWidth => {
            SpecifiedValue::BorderWidth(parse_border_width(property, component)?)
        }
        PropertySpecifiedValueKind::OverflowKeyword => {
            SpecifiedValue::Overflow(parse_overflow(property, component)?)
        }
        PropertySpecifiedValueKind::PositionKeyword => {
            SpecifiedValue::Position(parse_position(property, component)?)
        }
        PropertySpecifiedValueKind::FloatKeyword
        | PropertySpecifiedValueKind::ClearKeyword
        | PropertySpecifiedValueKind::BreakBetweenKeyword
        | PropertySpecifiedValueKind::BreakInsideKeyword => {
            parse_placement_keyword(property, component)?
        }
        PropertySpecifiedValueKind::ZIndex => {
            SpecifiedValue::ZIndex(parse_z_index(property, component)?)
        }
        PropertySpecifiedValueKind::Length => {
            SpecifiedValue::Length(parse_length(property, component)?)
        }
        PropertySpecifiedValueKind::LengthPercentageOrAuto => {
            SpecifiedValue::LengthPercentageOrAuto(parse_length_percentage_or_auto(
                property, component,
            )?)
        }
        PropertySpecifiedValueKind::LengthPercentageOrNone => {
            SpecifiedValue::LengthPercentageOrNone(parse_length_percentage_or_none(
                property, component,
            )?)
        }
    };

    Ok(specified)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpecifiedValueLimits {
    pub max_components_per_value: usize,
}

impl Default for SpecifiedValueLimits {
    fn default() -> Self {
        Self {
            max_components_per_value: 4_096,
        }
    }
}

fn sole_non_trivia_component<'a>(
    property: PropertyId,
    value: &'a DeclarationValue,
    limits: &SpecifiedValueLimits,
) -> Result<Option<&'a ValueComponent>, SpecifiedValueParseError> {
    if value.components.len() > limits.max_components_per_value {
        return Err(error(
            property,
            SpecifiedValueParseErrorKind::ResourceLimitExceeded,
        ));
    }

    let mut components = value
        .components
        .iter()
        .filter(|component| !is_trivia(component));
    let Some(component) = components.next() else {
        return Err(error(property, SpecifiedValueParseErrorKind::EmptyValue));
    };
    if components.next().is_some() {
        if matches!(
            property.metadata().specified_value,
            PropertySpecifiedValueKind::FontFamily
                | PropertySpecifiedValueKind::AdvancedLayout(_)
                | PropertySpecifiedValueKind::Visual(_)
                | PropertySpecifiedValueKind::DisplayKeyword
                | PropertySpecifiedValueKind::TextDecorationLineKeyword
        ) {
            return Ok(None);
        }
        return Err(error(
            property,
            SpecifiedValueParseErrorKind::UnexpectedComponentCount,
        ));
    }
    Ok(Some(component))
}

pub(super) fn is_trivia(component: &ValueComponent) -> bool {
    matches!(
        component,
        ValueComponent::Token(ValueToken::Whitespace { .. } | ValueToken::Comment { .. })
    )
}
