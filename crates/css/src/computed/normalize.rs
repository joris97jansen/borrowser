use crate::{
    PropertyId,
    specified::{
        SpecifiedColor, SpecifiedColorKeyword, SpecifiedColorSyntax, SpecifiedDisplayKeyword,
        SpecifiedLength, SpecifiedLengthPercentage, SpecifiedLengthPercentageOrAuto,
        SpecifiedLengthPercentageOrNone, SpecifiedZIndexValue,
    },
    values::{
        BorderStyle, CssLengthPercentageValue, CssLengthValue, CssPercentageValue, Display, Length,
        LengthPercentage, OutlineStyle, Percentage, TextDecorationLine, ZIndex,
    },
};

use super::value::{ComputedValueNormalizationError, ComputedValueNormalizationErrorKind};

pub(super) fn normalize_color(color: &SpecifiedColor) -> (u8, u8, u8, u8) {
    match color.syntax() {
        SpecifiedColorSyntax::Keyword(keyword) => normalize_color_keyword(*keyword),
        SpecifiedColorSyntax::Hex(hex) => hex.rgba(),
    }
}

pub(super) fn normalize_color_keyword(keyword: SpecifiedColorKeyword) -> (u8, u8, u8, u8) {
    match keyword {
        SpecifiedColorKeyword::Black => (0, 0, 0, 255),
        SpecifiedColorKeyword::Blue => (0, 0, 255, 255),
        SpecifiedColorKeyword::Cyan => (0, 255, 255, 255),
        SpecifiedColorKeyword::Gray => (128, 128, 128, 255),
        SpecifiedColorKeyword::Green => (0, 128, 0, 255),
        SpecifiedColorKeyword::Magenta => (255, 0, 255, 255),
        SpecifiedColorKeyword::Maroon => (128, 0, 0, 255),
        SpecifiedColorKeyword::Navy => (0, 0, 128, 255),
        SpecifiedColorKeyword::Olive => (128, 128, 0, 255),
        SpecifiedColorKeyword::Purple => (128, 0, 128, 255),
        SpecifiedColorKeyword::Red => (255, 0, 0, 255),
        SpecifiedColorKeyword::Silver => (192, 192, 192, 255),
        SpecifiedColorKeyword::Teal => (0, 128, 128, 255),
        SpecifiedColorKeyword::Transparent => (0, 0, 0, 0),
        SpecifiedColorKeyword::White => (255, 255, 255, 255),
        SpecifiedColorKeyword::Yellow => (255, 255, 0, 255),
    }
}

pub(super) fn normalize_display(display: SpecifiedDisplayKeyword) -> Display {
    match display {
        SpecifiedDisplayKeyword::Block => Display::Block,
        SpecifiedDisplayKeyword::Inline => Display::Inline,
        SpecifiedDisplayKeyword::InlineBlock => Display::InlineBlock,
        SpecifiedDisplayKeyword::ListItem => Display::ListItem,
        SpecifiedDisplayKeyword::Flex => Display::Flex,
        SpecifiedDisplayKeyword::None => Display::None,
    }
}

pub(super) fn normalize_border_style(style: crate::SpecifiedBorderStyleKeyword) -> BorderStyle {
    match style {
        crate::SpecifiedBorderStyleKeyword::None => BorderStyle::None,
        crate::SpecifiedBorderStyleKeyword::Solid => BorderStyle::Solid,
    }
}

pub(super) fn normalize_outline_style(style: crate::SpecifiedOutlineStyleKeyword) -> OutlineStyle {
    match style {
        crate::SpecifiedOutlineStyleKeyword::None => OutlineStyle::None,
        crate::SpecifiedOutlineStyleKeyword::Solid => OutlineStyle::Solid,
    }
}

pub(super) fn normalize_text_decoration_line(
    line: crate::SpecifiedTextDecorationLineKeyword,
) -> TextDecorationLine {
    match line {
        crate::SpecifiedTextDecorationLineKeyword::None => TextDecorationLine::None,
        crate::SpecifiedTextDecorationLineKeyword::Underline => TextDecorationLine::Underline,
    }
}

pub(super) fn normalize_z_index(value: &SpecifiedZIndexValue) -> ZIndex {
    match value {
        SpecifiedZIndexValue::Auto { .. } => ZIndex::Auto,
        SpecifiedZIndexValue::Integer(value) => ZIndex::Integer(value.value()),
    }
}

pub(super) fn normalize_length(
    property: PropertyId,
    length: &SpecifiedLength,
    basis: crate::values::ViewportBasis,
) -> Result<Length, ComputedValueNormalizationError> {
    normalize_css_length(property, length.value(), basis)
}

fn normalize_css_length(
    property: PropertyId,
    length: &CssLengthValue,
    basis: crate::values::ViewportBasis,
) -> Result<Length, ComputedValueNormalizationError> {
    if !length.unit().is_viewport() {
        return normalize_px_scalar(property, length.numeric_value()).map(Length::Px);
    }
    let axis = basis.axis(length.unit()).ok_or_else(|| {
        ComputedValueNormalizationError::new(
            property,
            ComputedValueNormalizationErrorKind::ViewportBasisUnavailable,
        )
    })?;
    let scaled = length.numeric_value() * (f64::from(axis) / 100.0);
    if !scaled.is_finite()
        || (property != PropertyId::LineHeight && scaled.abs() > f64::from(f32::MAX))
    {
        return Err(ComputedValueNormalizationError::new(
            property,
            ComputedValueNormalizationErrorKind::LengthOutOfRange,
        ));
    }
    let limit = viewport_limit(property);
    let px = scaled.clamp(-limit, limit) as f32;
    Ok(Length::Px(if px == 0.0 { 0.0 } else { px }))
}

/// Leave headroom for sums of edges, outlines and accumulated positions.
/// Physical font capacity is evaluated separately at the point of glyph use.
pub(super) fn viewport_limit(property: PropertyId) -> f64 {
    if property == PropertyId::FontSize {
        1024.0
    } else {
        16_777_216.0
    }
}

pub(super) fn normalize_line_height(
    value: &SpecifiedLengthPercentage,
    basis: crate::values::ViewportBasis,
    Length::Px(font_px): Length,
) -> Result<Length, ComputedValueNormalizationError> {
    let property = PropertyId::LineHeight;
    let px = match value.value() {
        CssLengthPercentageValue::Length(length) => {
            let Length::Px(px) = normalize_css_length(property, length, basis)?;
            f64::from(px)
        }
        CssLengthPercentageValue::Percentage(percentage) => {
            percentage.numeric_value() * (f64::from(font_px) / 100.0)
        }
    };
    Ok(Length::Px(px.min(viewport_limit(property)) as f32))
}

pub(super) fn normalize_length_percentage_or_auto(
    property: PropertyId,
    value: &SpecifiedLengthPercentageOrAuto,
    basis: crate::values::ViewportBasis,
) -> Result<Option<LengthPercentage>, ComputedValueNormalizationError> {
    match value {
        SpecifiedLengthPercentageOrAuto::LengthPercentage(value) => {
            normalize_length_percentage(property, value, basis).map(Some)
        }
        SpecifiedLengthPercentageOrAuto::Auto { .. } => Ok(None),
    }
}

pub(super) fn normalize_length_percentage_or_none(
    property: PropertyId,
    value: &SpecifiedLengthPercentageOrNone,
    basis: crate::values::ViewportBasis,
) -> Result<Option<LengthPercentage>, ComputedValueNormalizationError> {
    match value {
        SpecifiedLengthPercentageOrNone::LengthPercentage(value) => {
            normalize_length_percentage(property, value, basis).map(Some)
        }
        SpecifiedLengthPercentageOrNone::None { .. } => Ok(None),
    }
}

pub(super) fn normalize_length_percentage(
    property: PropertyId,
    value: &SpecifiedLengthPercentage,
    basis: crate::values::ViewportBasis,
) -> Result<LengthPercentage, ComputedValueNormalizationError> {
    match value.value() {
        CssLengthPercentageValue::Length(length) => {
            normalize_css_length(property, length, basis).map(LengthPercentage::Length)
        }
        CssLengthPercentageValue::Percentage(percentage) => {
            normalize_css_percentage(property, percentage).map(LengthPercentage::Percentage)
        }
    }
}

fn normalize_css_percentage(
    property: PropertyId,
    percentage: &CssPercentageValue,
) -> Result<Percentage, ComputedValueNormalizationError> {
    let percent = normalize_px_scalar(property, percentage.numeric_value())?;
    Percentage::from_percent(percent).ok_or_else(|| {
        ComputedValueNormalizationError::new(
            property,
            ComputedValueNormalizationErrorKind::LengthOutOfRange,
        )
    })
}

fn normalize_px_scalar(
    property: PropertyId,
    value: f64,
) -> Result<f32, ComputedValueNormalizationError> {
    debug_assert!(
        value.is_finite(),
        "specified length values must carry a finite validated scalar"
    );
    if !value.is_finite() {
        return Err(ComputedValueNormalizationError::new(
            property,
            ComputedValueNormalizationErrorKind::LengthOutOfRange,
        ));
    }
    if value == 0.0 {
        return Ok(0.0);
    }

    let value = value as f32;
    if !value.is_finite() {
        return Err(ComputedValueNormalizationError::new(
            property,
            ComputedValueNormalizationErrorKind::LengthOutOfRange,
        ));
    }

    Ok(value)
}
