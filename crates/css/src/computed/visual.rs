use std::sync::Arc;

use crate::{
    PropertyId, StylesheetSourceId,
    values::{
        CssLengthPercentageValue, CssLengthValue, Length, LengthPercentage, Percentage,
        ViewportBasis, visual::*,
    },
};

use super::{
    normalize::{normalize_color, normalize_css_length, normalize_css_length_percentage},
    value::ComputedValueNormalizationError,
};

pub(super) fn normalize_visual(
    property: PropertyId,
    value: &SpecifiedVisualValue,
    basis: ViewportBasis,
    stylesheet: Option<StylesheetSourceId>,
) -> Result<ComputedVisualValue, ComputedValueNormalizationError> {
    use VisualValue::*;
    let length =
        |value: &CssLengthPercentageValue| normalize_css_length_percentage(property, value, basis);
    let length_or_zero = |value: &Option<CssLengthPercentageValue>| {
        value
            .as_ref()
            .map(&length)
            .transpose()
            .map(|value| Some(value.unwrap_or(ZERO)))
    };
    let absolute = |value: &CssLengthValue| normalize_css_length(property, value, basis);
    let absolute_or_zero = |value: &Option<CssLengthValue>| {
        value
            .as_ref()
            .map(&absolute)
            .transpose()
            .map(|value| Some(value.unwrap_or(Length::Px(0.0))))
    };
    let color = |value: &Option<_>| {
        value.as_ref().map_or(VisualColor::CurrentColor, |value| {
            VisualColor::Rgba(normalize_color(value))
        })
    };
    let position = |[x, y]: &[PositionComponent<_>; 2]| {
        let axis = |value: &PositionComponent<_>| -> Result<_, ComputedValueNormalizationError> {
            let value = match value {
                PositionComponent::Start => percent(0.0),
                PositionComponent::Center => percent(50.0),
                PositionComponent::End => percent(100.0),
                PositionComponent::LengthPercentage(value) => length(value)?,
            };
            Ok(PositionComponent::LengthPercentage(value))
        };
        Ok([axis(x)?, axis(y)?])
    };
    let shadow = |value: &Shadow<_, _>, box_shadow| -> Result<_, ComputedValueNormalizationError> {
        Ok(Shadow {
            x: absolute(&value.x)?,
            y: absolute(&value.y)?,
            blur: absolute_or_zero(&value.blur)?,
            spread: if box_shadow {
                absolute_or_zero(&value.spread)?
            } else {
                None
            },
            inset: value.inset,
            color: color(&value.color),
        })
    };
    Ok(match value {
        BackgroundImage(values) => BackgroundImage(values.try_map(|value| {
            Ok(match value {
                CssImage::None => CssImage::None,
                CssImage::Url(url) => CssImage::Url(VisualUrl {
                    text: url.text.clone(),
                    stylesheet,
                }),
                CssImage::LinearGradient(value) => {
                    CssImage::LinearGradient(Arc::new(LinearGradient {
                        repeating: value.repeating,
                        direction: value.direction,
                        stops: value
                            .stops
                            .iter()
                            .map(|stop| {
                                Ok(GradientStop {
                                    color: color(&stop.color),
                                    position: stop.position.as_ref().map(length).transpose()?,
                                })
                            })
                            .collect::<Result<_, ComputedValueNormalizationError>>()?,
                    }))
                }
            })
        })?),
        BackgroundRepeat(values) => BackgroundRepeat(values.clone()),
        BackgroundPosition(values) => BackgroundPosition(values.try_map(position)?),
        BackgroundSize(values) => BackgroundSize(values.try_map(|value| {
            Ok(match value {
                self::BackgroundSize::Cover => self::BackgroundSize::Cover,
                self::BackgroundSize::Contain => self::BackgroundSize::Contain,
                self::BackgroundSize::Explicit([x, y]) => self::BackgroundSize::Explicit([
                    x.as_ref().map(length).transpose()?,
                    y.as_ref().map(length).transpose()?,
                ]),
            })
        })?),
        BackgroundOrigin(values) => BackgroundOrigin(values.clone()),
        BackgroundClip(values) => BackgroundClip(values.clone()),
        BackgroundAttachment(values) => BackgroundAttachment(values.clone()),
        CornerRadius([x, y]) => CornerRadius([length(x)?, length(y)?]),
        BoxShadow(values) => BoxShadow(normalize_list(values, |value| shadow(value, true))?),
        TextShadow(values) => TextShadow(normalize_list(values, |value| shadow(value, false))?),
        Opacity(value) => Opacity(scalar(value.get().clamp(0.0, 1.0))),
        Transform(values) => Transform(normalize_list(values, |value| {
            use TransformFunction::*;
            Ok(match value {
                Matrix(values) => Matrix(*values),
                Translate([x, y]) => Translate([length_or_zero(x)?, length_or_zero(y)?]),
                Scale(values) => Scale(*values),
                Rotate(value) => Rotate(*value),
                Skew(values) => Skew(*values),
            })
        })?),
        TransformOrigin(value) => TransformOrigin(position(value)?),
        Filter(values) => Filter(normalize_list(values, |value| {
            use FilterFunction::*;
            Ok(match value {
                Blur(value) => Blur(absolute_or_zero(value)?),
                Brightness(value) => Brightness(*value),
                Contrast(value) => Contrast(*value),
                Grayscale(value) => Grayscale(scalar(value.get().min(1.0))),
                Opacity(value) => Opacity(scalar(value.get().min(1.0))),
            })
        })?),
    })
}

const ZERO: LengthPercentage = LengthPercentage::Length(Length::Px(0.0));

fn percent(value: f32) -> LengthPercentage {
    LengthPercentage::Percentage(Percentage::from_percent(value).expect("fixed position percent"))
}

fn normalize_list<T, U>(
    values: &Option<Arc<[T]>>,
    map: impl FnMut(&T) -> Result<U, ComputedValueNormalizationError>,
) -> Result<Option<Arc<[U]>>, ComputedValueNormalizationError> {
    values
        .as_ref()
        .map(|values| values.iter().map(map).collect())
        .transpose()
}
