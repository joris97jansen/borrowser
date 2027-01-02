use std::sync::Arc;

use crate::{
    PropertyId,
    model::{ValueComponent, ValueFunction, ValueSymbol, ValueToken},
    values::{CssLengthPercentageValue, CssLengthValue, CssNumberScalar, visual::*},
};

use super::{
    color::parse_color,
    core::{decode_text, keyword_value, number_value_from_parts, unsupported_component_error},
    error::{SpecifiedValueParseError, SpecifiedValueParseErrorKind as ErrorKind, error},
    length::{parse_length, parse_length_percentage},
    parse::is_trivia,
    value::SpecifiedColor,
};

mod background;
mod effects;

pub(super) fn parse_visual(
    property: PropertyId,
    kind: VisualValueKind,
    components: &[&ValueComponent],
) -> Result<SpecifiedVisualValue, SpecifiedValueParseError> {
    use VisualValue as Value;
    use VisualValueKind as Kind;
    let parser = VisualParser { property };
    Ok(match kind {
        Kind::BackgroundImage => Value::BackgroundImage(
            parser.layers(components, |layer| parser.image(parser.one(layer)?))?,
        ),
        Kind::BackgroundRepeat => {
            Value::BackgroundRepeat(parser.layers(components, |layer| parser.repeat(layer))?)
        }
        Kind::BackgroundPosition => {
            Value::BackgroundPosition(parser.layers(components, |layer| parser.position(layer))?)
        }
        Kind::BackgroundSize => {
            Value::BackgroundSize(parser.layers(components, |layer| parser.size(layer))?)
        }
        Kind::BackgroundOrigin => Value::BackgroundOrigin(parser.layers(components, |layer| {
            parser.background_box(parser.one(layer)?)
        })?),
        Kind::BackgroundClip => Value::BackgroundClip(parser.layers(components, |layer| {
            parser.background_box(parser.one(layer)?)
        })?),
        Kind::BackgroundAttachment => Value::BackgroundAttachment(
            parser.layers(components, |layer| parser.attachment(parser.one(layer)?))?,
        ),
        Kind::CornerRadius => Value::CornerRadius(match *components {
            [x] => {
                let x = parser.length_percentage(x)?;
                [x.clone(), x]
            }
            [x, y] => [parser.length_percentage(x)?, parser.length_percentage(y)?],
            _ => return Err(parser.error(ErrorKind::UnexpectedComponentCount)),
        }),
        Kind::BoxShadow => Value::BoxShadow(parser.shadows(components, true)?),
        Kind::TextShadow => Value::TextShadow(parser.shadows(components, false)?),
        Kind::Opacity => Value::Opacity(parser.number(parser.one(components)?, true)?),
        Kind::Transform => {
            Value::Transform(parser.effect_list(components, |function| parser.transform(function))?)
        }
        Kind::TransformOrigin => Value::TransformOrigin(parser.position(components)?),
        Kind::Filter => {
            Value::Filter(parser.effect_list(components, |function| parser.filter(function))?)
        }
    })
}

/// First viewport length in traversal order, for the existing CSS dependency
/// diagnostic and viewport availability checks.
impl SpecifiedVisualValue {
    pub(crate) fn viewport_length(&self) -> Option<&CssLengthValue> {
        fn length(value: &CssLengthPercentageValue) -> Option<&CssLengthValue> {
            match value {
                CssLengthPercentageValue::Length(length) if length.unit().is_viewport() => {
                    Some(length)
                }
                _ => None,
            }
        }
        fn position(
            value: &[PositionComponent<CssLengthPercentageValue>; 2],
        ) -> Option<&CssLengthValue> {
            value.iter().find_map(|value| match value {
                PositionComponent::LengthPercentage(value) => length(value),
                _ => None,
            })
        }
        match self {
            Self::BackgroundImage(values) => {
                values.as_slice().iter().find_map(|value| match value {
                    CssImage::LinearGradient(value) => value
                        .stops
                        .iter()
                        .find_map(|stop| stop.position.as_ref().and_then(length)),
                    _ => None,
                })
            }
            Self::BackgroundPosition(values) => values.as_slice().iter().find_map(position),
            Self::BackgroundSize(values) => {
                values.as_slice().iter().find_map(|value| match value {
                    BackgroundSize::Explicit(pair) => pair.iter().flatten().find_map(length),
                    _ => None,
                })
            }
            Self::CornerRadius(values) => values.iter().find_map(length),
            Self::BoxShadow(Some(values)) | Self::TextShadow(Some(values)) => {
                values.iter().find_map(|value| {
                    [&value.x, &value.y]
                        .into_iter()
                        .chain(value.blur.iter())
                        .chain(value.spread.iter())
                        .find(|length| length.unit().is_viewport())
                })
            }
            Self::Transform(Some(values)) => values.iter().find_map(|value| match value {
                TransformFunction::Translate(pair) => pair.iter().flatten().find_map(length),
                _ => None,
            }),
            Self::TransformOrigin(value) => position(value),
            Self::Filter(Some(values)) => values.iter().find_map(|value| match value {
                FilterFunction::Blur(Some(value)) => value.unit().is_viewport().then_some(value),
                _ => None,
            }),
            _ => None,
        }
    }
}

pub(super) struct VisualParser {
    pub(super) property: PropertyId,
}

impl VisualParser {
    fn error(&self, kind: ErrorKind) -> SpecifiedValueParseError {
        error(self.property, kind)
    }

    fn one<'a>(
        &self,
        components: &[&'a ValueComponent],
    ) -> Result<&'a ValueComponent, SpecifiedValueParseError> {
        match *components {
            [component] => Ok(component),
            _ => Err(self.error(ErrorKind::UnexpectedComponentCount)),
        }
    }

    pub(super) fn keyword(
        &self,
        component: &ValueComponent,
    ) -> Result<Option<String>, SpecifiedValueParseError> {
        Ok(keyword_value(self.property, component)?.map(|value| value.canonical().to_owned()))
    }

    fn is_none(&self, components: &[&ValueComponent]) -> Result<bool, SpecifiedValueParseError> {
        match *components {
            [component] => Ok(self.keyword(component)?.as_deref() == Some("none")),
            _ => Ok(false),
        }
    }

    fn color(
        &self,
        component: &ValueComponent,
    ) -> Result<Option<SpecifiedColor>, SpecifiedValueParseError> {
        if self.keyword(component)?.as_deref() == Some("currentcolor") {
            Ok(None)
        } else {
            parse_color(self.property, component).map(Some)
        }
    }

    fn length(
        &self,
        component: &ValueComponent,
    ) -> Result<CssLengthValue, SpecifiedValueParseError> {
        parse_length(self.property, component).map(|value| value.value().clone())
    }

    fn length_percentage(
        &self,
        component: &ValueComponent,
    ) -> Result<CssLengthPercentageValue, SpecifiedValueParseError> {
        parse_length_percentage(self.property, component).map(|value| value.value().clone())
    }

    fn number(
        &self,
        component: &ValueComponent,
        allow_percent: bool,
    ) -> Result<CssNumberScalar, SpecifiedValueParseError> {
        let (span, kind, text, divisor) = match component {
            ValueComponent::Token(ValueToken::Number { span, kind, text }) => {
                (*span, *kind, text, 1.0)
            }
            ValueComponent::Token(ValueToken::Percentage { span, kind, text }) if allow_percent => {
                (*span, *kind, text, 100.0)
            }
            _ => return Err(unsupported_component_error(self.property, component)),
        };
        let value =
            number_value_from_parts(self.property, span, kind, text)?.numeric_value() / divisor;
        Ok(scalar(value))
    }

    fn angle(
        &self,
        component: &ValueComponent,
        allow_unitless_zero: bool,
    ) -> Result<CssNumberScalar, SpecifiedValueParseError> {
        let ValueComponent::Token(ValueToken::Dimension {
            span,
            kind,
            number,
            unit,
        }) = component
        else {
            if allow_unitless_zero && self.number(component, false)?.get() == 0.0 {
                return Ok(scalar(0.0));
            }
            return Err(unsupported_component_error(self.property, component));
        };
        let value = number_value_from_parts(self.property, *span, *kind, number)?.numeric_value();
        let unit = decode_text(self.property, unit, false)?.to_ascii_lowercase();
        let degrees = match unit.as_str() {
            "deg" => value,
            "grad" => value * 0.9,
            "rad" => value.to_degrees(),
            "turn" => value * 360.0,
            _ => return Err(self.error(ErrorKind::UnsupportedLengthUnit)),
        };
        CssNumberScalar::new(degrees)
            .map(|number| scalar(number.get()))
            .ok_or_else(|| self.error(ErrorKind::NumberOutOfRange))
    }

    fn function_name(&self, function: &ValueFunction) -> Result<String, SpecifiedValueParseError> {
        decode_text(self.property, &function.name, false).map(|value| value.to_ascii_lowercase())
    }
}

fn function_components(function: &ValueFunction) -> Vec<&ValueComponent> {
    function
        .components
        .iter()
        .filter(|component| !is_trivia(component))
        .collect()
}

pub(super) fn comma(component: &ValueComponent) -> bool {
    matches!(
        component,
        ValueComponent::Token(ValueToken::Symbol {
            kind: ValueSymbol::Comma,
            ..
        })
    )
}

pub(super) fn slash(component: &ValueComponent) -> bool {
    matches!(
        component,
        ValueComponent::Token(ValueToken::Delim { value: '/', .. })
    )
}
