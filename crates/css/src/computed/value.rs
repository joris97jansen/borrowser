use crate::values::{
    AdvancedLayoutValueKind, ComputedAdvancedLayoutValue,
    visual::{ComputedVisualValue, VisualValueKind},
};
use crate::{
    InitialStyleValue, PropertyComputedValueKind, PropertyId, StylesheetSourceId,
    specified::{
        BorderWidthKeyword, SpecifiedBorderWidth, SpecifiedFontWeight, SpecifiedLineHeight,
        SpecifiedPropertyValue, SpecifiedTextDecorationThickness, SpecifiedValue,
    },
    values::{
        BorderStyle, BreakBetween, BreakInside, Clear, Display, Float, FontFamilyList, FontStyle,
        FontWeight, Length, LengthPercentage, LineHeight, OutlineStyle, Overflow, OverflowWrap,
        Position, TextAlign, TextDecorationColor, TextDecorationLines, TextDecorationStyle,
        TextDecorationThickness, TextTransform, TextUnderlinePosition, VerticalAlign, WhiteSpace,
        WordBreak, ZIndex,
    },
};

use super::{
    format::format_length,
    normalize::{
        normalize_color, normalize_length, normalize_length_percentage,
        normalize_length_percentage_or_auto, normalize_length_percentage_or_none,
        normalize_line_height, normalize_outline_style, normalize_z_index,
    },
};

/// Typed computed-value surface for the current supported property subset.
#[derive(Clone, Debug, PartialEq)]
pub enum ComputedValue {
    Visual(ComputedVisualValue),
    CurrentColor,
    AdvancedLayout(ComputedAdvancedLayoutValue),
    BorderStyle(BorderStyle),
    OutlineStyle(OutlineStyle),
    TextDecorationLine(TextDecorationLines),
    TextDecorationColor(TextDecorationColor),
    TextDecorationStyle(TextDecorationStyle),
    TextDecorationThickness(TextDecorationThickness),
    TextUnderlinePosition(TextUnderlinePosition),
    FontFamily(FontFamilyList),
    FontStyle(FontStyle),
    FontWeight(FontWeight),
    LineHeight(LineHeight),
    OverflowWrap(OverflowWrap),
    TextAlign(TextAlign),
    VerticalAlign(VerticalAlign),
    TextTransform(TextTransform),
    WhiteSpace(WhiteSpace),
    WordBreak(WordBreak),

    Color((u8, u8, u8, u8)),
    Display(Display),
    Overflow(Overflow),
    Position(Position),
    Float(Float),
    Clear(Clear),
    BreakBetween(BreakBetween),
    BreakInside(BreakInside),
    ZIndex(ZIndex),
    Length(Length),
    LengthPercentageOrAuto(Option<LengthPercentage>),
    LengthPercentageOrNone(Option<LengthPercentage>),
}

impl ComputedValue {
    pub fn discriminant(&self) -> ComputedValueDiscriminant {
        match self {
            Self::Visual(value) => ComputedValueDiscriminant::Visual(value.kind()),
            Self::CurrentColor => ComputedValueDiscriminant::Color,
            Self::AdvancedLayout(value) => ComputedValueDiscriminant::AdvancedLayout(value.kind()),
            Self::BorderStyle(_) => ComputedValueDiscriminant::BorderStyle,
            Self::OutlineStyle(_) => ComputedValueDiscriminant::OutlineStyle,
            Self::TextDecorationLine(_) => ComputedValueDiscriminant::TextDecorationLine,
            Self::TextDecorationColor(_) => ComputedValueDiscriminant::TextDecorationColor,
            Self::TextDecorationStyle(_) => ComputedValueDiscriminant::TextDecorationStyle,
            Self::TextDecorationThickness(_) => ComputedValueDiscriminant::TextDecorationThickness,
            Self::TextUnderlinePosition(_) => ComputedValueDiscriminant::TextUnderlinePosition,
            Self::FontFamily(_) => ComputedValueDiscriminant::FontFamily,
            Self::FontStyle(_) => ComputedValueDiscriminant::FontStyle,
            Self::FontWeight(_) => ComputedValueDiscriminant::FontWeight,
            Self::LineHeight(_) => ComputedValueDiscriminant::LineHeight,
            Self::OverflowWrap(_) => ComputedValueDiscriminant::OverflowWrap,
            Self::TextAlign(_) => ComputedValueDiscriminant::TextAlign,
            Self::VerticalAlign(_) => ComputedValueDiscriminant::VerticalAlign,
            Self::TextTransform(_) => ComputedValueDiscriminant::TextTransform,
            Self::WhiteSpace(_) => ComputedValueDiscriminant::WhiteSpace,
            Self::WordBreak(_) => ComputedValueDiscriminant::WordBreak,

            Self::Color(_) => ComputedValueDiscriminant::Color,
            Self::Display(_) => ComputedValueDiscriminant::Display,
            Self::Overflow(_) => ComputedValueDiscriminant::Overflow,
            Self::Position(_) => ComputedValueDiscriminant::Position,
            Self::Float(_) => ComputedValueDiscriminant::Float,
            Self::Clear(_) => ComputedValueDiscriminant::Clear,
            Self::BreakBetween(_) => ComputedValueDiscriminant::BreakBetween,
            Self::BreakInside(_) => ComputedValueDiscriminant::BreakInside,
            Self::ZIndex(_) => ComputedValueDiscriminant::ZIndex,
            Self::Length(_) => ComputedValueDiscriminant::Length,
            Self::LengthPercentageOrAuto(_) => ComputedValueDiscriminant::LengthPercentageOrAuto,
            Self::LengthPercentageOrNone(_) => ComputedValueDiscriminant::LengthPercentageOrNone,
        }
    }

    pub fn from_initial(property: PropertyId) -> Self {
        match property.initial_value() {
            InitialStyleValue::Visual(kind) => Self::Visual(kind.initial_value()),
            InitialStyleValue::BorderWidthMedium => {
                Self::Length(Length::Px(BorderWidthKeyword::Medium.px()))
            }
            InitialStyleValue::AdvancedLayout(value) => Self::AdvancedLayout(value.into()),
            InitialStyleValue::BorderStyleNone => Self::BorderStyle(BorderStyle::None),
            InitialStyleValue::OutlineStyleNone => Self::OutlineStyle(OutlineStyle::None),
            InitialStyleValue::TextDecorationLineNone => {
                Self::TextDecorationLine(TextDecorationLines::NONE)
            }
            InitialStyleValue::CurrentColor if property == PropertyId::TextDecorationColor => {
                Self::TextDecorationColor(TextDecorationColor::CurrentColor)
            }
            InitialStyleValue::CurrentColor => Self::CurrentColor,
            InitialStyleValue::TextDecorationStyleSolid => {
                Self::TextDecorationStyle(TextDecorationStyle::Solid)
            }
            InitialStyleValue::TextDecorationThicknessAuto => {
                Self::TextDecorationThickness(TextDecorationThickness::Auto)
            }
            InitialStyleValue::TextUnderlinePositionAuto => {
                Self::TextUnderlinePosition(TextUnderlinePosition::Auto)
            }
            InitialStyleValue::ColorBlack => Self::Color((0, 0, 0, 255)),
            InitialStyleValue::TransparentColor => Self::Color((0, 0, 0, 0)),
            InitialStyleValue::DisplayInline => Self::Display(Display::Inline),
            InitialStyleValue::FontSizePx16 => Self::Length(Length::Px(16.0)),
            InitialStyleValue::FontFamilyDefault => Self::FontFamily(FontFamilyList::default()),
            InitialStyleValue::FontStyleNormal => Self::FontStyle(FontStyle::Normal),
            InitialStyleValue::FontWeightNormal => Self::FontWeight(FontWeight::NORMAL),
            InitialStyleValue::LineHeightNormal => Self::LineHeight(LineHeight::Normal),
            InitialStyleValue::OverflowWrapNormal => Self::OverflowWrap(OverflowWrap::Normal),
            InitialStyleValue::TextAlignStart => Self::TextAlign(TextAlign::Start),
            InitialStyleValue::VerticalAlignBaseline => {
                Self::VerticalAlign(VerticalAlign::Baseline)
            }
            InitialStyleValue::TextTransformNone => Self::TextTransform(TextTransform::None),
            InitialStyleValue::WhiteSpaceNormal => Self::WhiteSpace(WhiteSpace::Normal),
            InitialStyleValue::WordBreakNormal => Self::WordBreak(WordBreak::Normal),

            InitialStyleValue::ZeroPx => Self::Length(Length::Px(0.0)),
            InitialStyleValue::AutoKeyword => Self::LengthPercentageOrAuto(None),
            InitialStyleValue::NoneKeyword => Self::LengthPercentageOrNone(None),
            InitialStyleValue::OverflowVisible => Self::Overflow(Overflow::Visible),
            InitialStyleValue::PositionStatic => Self::Position(Position::Static),
            InitialStyleValue::ZIndexAuto => Self::ZIndex(ZIndex::Auto),
            InitialStyleValue::FloatNone => Self::Float(Float::None),
            InitialStyleValue::ClearNone => Self::Clear(Clear::None),
            InitialStyleValue::BreakBetweenAuto => Self::BreakBetween(BreakBetween::Auto),
            InitialStyleValue::BreakInsideAuto => Self::BreakInside(BreakInside::Auto),
        }
    }

    /// Normalizes a property-aware specified value into its runtime computed
    /// value representation.
    ///
    /// This performs canonical value conversion only. It does not apply
    /// inheritance, initial/default fallback, layout-dependent resolution, or
    /// UA/HTML bridge defaults. Without an element to supply a computed font
    /// size, this form uses the initial font size for line-height percentages.
    pub fn from_specified(
        specified: &SpecifiedPropertyValue,
    ) -> Result<Self, ComputedValueNormalizationError> {
        Self::from_specified_with_context(specified, Default::default(), None, None)
    }

    pub(super) fn from_specified_with_context(
        specified: &SpecifiedPropertyValue,
        basis: crate::values::ViewportBasis,
        font_size: Option<Length>,
        stylesheet: Option<StylesheetSourceId>,
    ) -> Result<Self, ComputedValueNormalizationError> {
        let property = specified.property();
        let value = match specified.value() {
            SpecifiedValue::Visual { value, .. } => Self::Visual(super::visual::normalize_visual(
                property, value, basis, stylesheet,
            )?),
            SpecifiedValue::CurrentColor { .. } => Self::CurrentColor,
            SpecifiedValue::BorderWidth(value) => Self::Length(match value {
                SpecifiedBorderWidth::Keyword { value, .. } => Length::Px(value.px()),
                SpecifiedBorderWidth::Length(value) => normalize_length(property, value, basis)?,
            }),
            SpecifiedValue::AdvancedLayout { value, .. } => Self::AdvancedLayout(
                super::advanced_layout::normalize_advanced_layout(property, value, basis)?,
            ),
            SpecifiedValue::BorderStyle(border_style) => Self::BorderStyle(border_style.keyword()),
            SpecifiedValue::OutlineStyle(outline_style) => {
                Self::OutlineStyle(normalize_outline_style(outline_style.keyword()))
            }
            SpecifiedValue::TextDecorationLine { lines, .. } => Self::TextDecorationLine(*lines),
            SpecifiedValue::TextDecorationColor { color, .. } => Self::TextDecorationColor(
                color
                    .as_ref()
                    .map_or(TextDecorationColor::CurrentColor, |color| {
                        TextDecorationColor::Rgba(normalize_color(color))
                    }),
            ),
            SpecifiedValue::TextDecorationStyle { keyword, .. } => {
                Self::TextDecorationStyle(*keyword)
            }
            SpecifiedValue::TextDecorationThickness(thickness) => {
                Self::TextDecorationThickness(match thickness {
                    SpecifiedTextDecorationThickness::Auto { .. } => TextDecorationThickness::Auto,
                    SpecifiedTextDecorationThickness::FromFont { .. } => {
                        TextDecorationThickness::FromFont
                    }
                    SpecifiedTextDecorationThickness::LengthPercentage(value) => {
                        TextDecorationThickness::LengthPercentage(normalize_length_percentage(
                            property, value, basis,
                        )?)
                    }
                })
            }
            SpecifiedValue::TextUnderlinePosition { keyword, .. } => {
                Self::TextUnderlinePosition(*keyword)
            }
            SpecifiedValue::FontFamily { families, .. } => Self::FontFamily(families.clone()),
            SpecifiedValue::FontWeight(value) => Self::FontWeight(match value {
                SpecifiedFontWeight::Normal { .. } => FontWeight::NORMAL,
                SpecifiedFontWeight::Bold { .. } => FontWeight::BOLD,
                SpecifiedFontWeight::Number(value) => {
                    FontWeight::from_number(value.numeric_value()).ok_or_else(|| {
                        ComputedValueNormalizationError::new(
                            property,
                            ComputedValueNormalizationErrorKind::NumberOutOfRange,
                        )
                    })?
                }
            }),
            SpecifiedValue::LineHeight(value) => Self::LineHeight(match value {
                SpecifiedLineHeight::Normal { .. } => LineHeight::Normal,
                SpecifiedLineHeight::Number(number) => {
                    let value = number.numeric_value() as f32;
                    LineHeight::Number(if value == 0.0 { 0.0 } else { value })
                }
                SpecifiedLineHeight::LengthPercentage(value) => {
                    LineHeight::Length(normalize_line_height(
                        value,
                        basis,
                        font_size.unwrap_or_else(|| {
                            let Self::Length(initial) = Self::from_initial(PropertyId::FontSize)
                            else {
                                unreachable!("font-size has a length initial value");
                            };
                            initial
                        }),
                    )?)
                }
            }),
            SpecifiedValue::FontStyle { keyword, .. } => Self::FontStyle(*keyword),
            SpecifiedValue::OverflowWrap { keyword, .. } => Self::OverflowWrap(*keyword),
            SpecifiedValue::TextAlign { keyword, .. } => Self::TextAlign(*keyword),
            SpecifiedValue::VerticalAlign { keyword, .. } => Self::VerticalAlign(*keyword),
            SpecifiedValue::TextTransform { keyword, .. } => Self::TextTransform(*keyword),
            SpecifiedValue::WhiteSpace { keyword, .. } => Self::WhiteSpace(*keyword),
            SpecifiedValue::WordBreak { keyword, .. } => Self::WordBreak(*keyword),
            SpecifiedValue::Color(color) => Self::Color(normalize_color(color)),
            SpecifiedValue::Display(display) => Self::Display(display.keyword()),
            SpecifiedValue::Overflow(overflow) => {
                Self::Overflow(normalize_overflow(overflow.keyword()))
            }
            SpecifiedValue::Position(position) => {
                Self::Position(normalize_position(position.keyword()))
            }
            SpecifiedValue::Float { keyword, .. } => Self::Float(*keyword),
            SpecifiedValue::Clear { keyword, .. } => Self::Clear(*keyword),
            SpecifiedValue::BreakBetween { keyword, .. } => Self::BreakBetween(*keyword),
            SpecifiedValue::BreakInside { keyword, .. } => Self::BreakInside(*keyword),
            SpecifiedValue::ZIndex(z_index) => Self::ZIndex(normalize_z_index(z_index.value())),
            SpecifiedValue::Length(length) => {
                Self::Length(normalize_length(property, length, basis)?)
            }
            SpecifiedValue::LengthPercentageOrAuto(value) => Self::LengthPercentageOrAuto(
                normalize_length_percentage_or_auto(property, value, basis)?,
            ),
            SpecifiedValue::LengthPercentageOrNone(value) => Self::LengthPercentageOrNone(
                normalize_length_percentage_or_none(property, value, basis)?,
            ),
        };

        let expected = property.metadata().computed_value;
        let actual = value.discriminant();
        if actual != computed_value_discriminant(expected) {
            return Err(ComputedValueNormalizationError::new(
                property,
                ComputedValueNormalizationErrorKind::ValueKindMismatch { expected, actual },
            ));
        }

        Ok(value)
    }

    /// Stable one-line label for computed-value debug output.
    ///
    /// This is a public regression/debug contract. Do not replace it with
    /// derived formatting or parser-facing text.
    pub fn to_debug_label(&self) -> String {
        match *self {
            Self::AdvancedLayout(ref value) => {
                use std::fmt::Write;
                let mut out = String::new();
                value
                    .write_css_text(
                        &mut out,
                        |out, length| out.write_str(&format_length(*length)),
                        |out, value| out.write_str(&format_length_percentage(*value)),
                        |out, value| write!(out, "{value}"),
                        |out, (r, g, b, a)| write!(out, "rgba({r}, {g}, {b}, {a})"),
                        |out, length| out.write_str(&format_length(*length)),
                    )
                    .expect("write to string");
                out
            }
            Self::Visual(ref value) => {
                value.to_debug_label(|length| format_length_percentage(*length), format_length)
            }
            Self::CurrentColor => "currentcolor".into(),
            Self::BorderStyle(style) => style.as_css_keyword().into(),
            Self::OutlineStyle(style) => outline_style_keyword(style).to_string(),
            Self::TextDecorationLine(lines) => {
                let mut out = String::new();
                lines.write_css_text(&mut out).expect("write to string");
                out
            }
            Self::TextDecorationColor(TextDecorationColor::CurrentColor) => {
                "currentcolor".to_owned()
            }
            Self::TextDecorationColor(TextDecorationColor::Rgba(color)) => {
                Self::Color(color).to_debug_label()
            }
            Self::TextDecorationStyle(style) => style.as_css_keyword().to_owned(),
            Self::TextDecorationThickness(TextDecorationThickness::Auto) => "auto".to_owned(),
            Self::TextDecorationThickness(TextDecorationThickness::FromFont) => {
                "from-font".to_owned()
            }
            Self::TextDecorationThickness(TextDecorationThickness::LengthPercentage(value)) => {
                format_length_percentage(value)
            }
            Self::TextUnderlinePosition(position) => position.as_css_keyword().to_owned(),
            Self::FontFamily(ref families) => families.to_css_text(),
            Self::FontWeight(weight) => weight.number().to_string(),
            Self::LineHeight(LineHeight::Normal) => "normal".to_owned(),
            Self::LineHeight(LineHeight::Number(number)) => number.to_string(),
            Self::LineHeight(LineHeight::Length(length)) => format_length(length),
            Self::FontStyle(keyword) => keyword.as_css_keyword().to_owned(),
            Self::OverflowWrap(keyword) => keyword.as_css_keyword().to_owned(),
            Self::TextAlign(keyword) => keyword.as_css_keyword().to_owned(),
            Self::VerticalAlign(keyword) => keyword.as_css_keyword().to_owned(),
            Self::TextTransform(keyword) => keyword.as_css_keyword().to_owned(),
            Self::WhiteSpace(keyword) => keyword.as_css_keyword().to_owned(),
            Self::WordBreak(keyword) => keyword.as_css_keyword().to_owned(),
            Self::Color((r, g, b, a)) => format!("rgba({r}, {g}, {b}, {a})"),
            Self::Display(display) => display.as_css_keyword().to_string(),
            Self::Overflow(overflow) => overflow_keyword(overflow).to_string(),
            Self::Position(position) => position_keyword(position).to_string(),
            Self::Float(value) => value.as_css_keyword().to_string(),
            Self::Clear(value) => value.as_css_keyword().to_string(),
            Self::BreakBetween(value) => value.as_css_keyword().to_string(),
            Self::BreakInside(value) => value.as_css_keyword().to_string(),
            Self::ZIndex(z_index) => z_index_debug_label(z_index),
            Self::Length(length) => format_length(length),
            Self::LengthPercentageOrAuto(Some(value)) => format_length_percentage(value),
            Self::LengthPercentageOrAuto(None) => "auto".to_string(),
            Self::LengthPercentageOrNone(Some(value)) => format_length_percentage(value),
            Self::LengthPercentageOrNone(None) => "none".to_string(),
        }
    }
}

/// Error returned when a parsed specified value cannot be normalized into the
/// computed-value contract for its property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComputedValueNormalizationError {
    property: PropertyId,
    kind: ComputedValueNormalizationErrorKind,
}

impl ComputedValueNormalizationError {
    pub(super) fn new(property: PropertyId, kind: ComputedValueNormalizationErrorKind) -> Self {
        Self { property, kind }
    }

    pub fn property(&self) -> PropertyId {
        self.property
    }

    pub fn kind(&self) -> ComputedValueNormalizationErrorKind {
        self.kind
    }
}

impl std::fmt::Display for ComputedValueNormalizationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "property '{}' specified value could not be normalized: {}",
            self.property.name(),
            self.kind.as_debug_label()
        )
    }
}

impl std::error::Error for ComputedValueNormalizationError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComputedValueNormalizationErrorKind {
    ViewportBasisUnavailable,
    LengthOutOfRange,
    NumberOutOfRange,
    ValueKindMismatch {
        expected: PropertyComputedValueKind,
        actual: ComputedValueDiscriminant,
    },
}

impl ComputedValueNormalizationErrorKind {
    pub fn as_debug_label(self) -> &'static str {
        match self {
            Self::ViewportBasisUnavailable => "viewport-basis-unavailable",
            Self::LengthOutOfRange => "length-out-of-range",
            Self::NumberOutOfRange => "number-out-of-range",
            Self::ValueKindMismatch { .. } => "value-kind-mismatch",
        }
    }
}

/// Runtime-discriminant for `ComputedValue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComputedValueDiscriminant {
    Visual(VisualValueKind),
    AdvancedLayout(AdvancedLayoutValueKind),
    BorderStyle,
    OutlineStyle,
    TextDecorationLine,
    TextDecorationColor,
    TextDecorationStyle,
    TextDecorationThickness,
    TextUnderlinePosition,
    FontFamily,
    FontStyle,
    FontWeight,
    LineHeight,
    OverflowWrap,
    TextAlign,
    VerticalAlign,
    TextTransform,
    WhiteSpace,
    WordBreak,
    Color,
    Display,
    Overflow,
    Position,
    Float,
    Clear,
    BreakBetween,
    BreakInside,
    ZIndex,
    Length,
    LengthPercentageOrAuto,
    LengthPercentageOrNone,
}

impl ComputedValueDiscriminant {
    pub fn as_debug_label(self) -> &'static str {
        match self {
            Self::Visual(kind) => kind.as_debug_label(),
            Self::AdvancedLayout(kind) => kind.as_debug_label(),
            Self::BorderStyle => "border-style",
            Self::OutlineStyle => "outline-style",
            Self::TextDecorationLine => "text-decoration-line",
            Self::TextDecorationColor => "text-decoration-color",
            Self::TextDecorationStyle => "text-decoration-style",
            Self::TextDecorationThickness => "text-decoration-thickness",
            Self::TextUnderlinePosition => "text-underline-position",
            Self::FontFamily => "font-family",
            Self::FontStyle => "font-style",
            Self::FontWeight => "font-weight",
            Self::LineHeight => "line-height",
            Self::OverflowWrap => "overflow-wrap",
            Self::TextAlign => "text-align",
            Self::VerticalAlign => "vertical-align",
            Self::TextTransform => "text-transform",
            Self::WhiteSpace => "white-space",
            Self::WordBreak => "word-break",

            Self::Color => "color",
            Self::Display => "display",
            Self::Overflow => "overflow",
            Self::Position => "position",
            Self::Float => "float",
            Self::Clear => "clear",
            Self::BreakBetween => "break-between",
            Self::BreakInside => "break-inside",
            Self::ZIndex => "z-index",
            Self::Length => "length",
            Self::LengthPercentageOrAuto => "length-percentage-or-auto",
            Self::LengthPercentageOrNone => "length-percentage-or-none",
        }
    }
}

pub fn normalize_specified_value(
    specified: &SpecifiedPropertyValue,
) -> Result<ComputedValue, ComputedValueNormalizationError> {
    ComputedValue::from_specified(specified)
}

pub(super) fn computed_value_discriminant(
    kind: PropertyComputedValueKind,
) -> ComputedValueDiscriminant {
    match kind {
        PropertyComputedValueKind::Visual(kind) => ComputedValueDiscriminant::Visual(kind),
        PropertyComputedValueKind::VisualColor => ComputedValueDiscriminant::Color,
        PropertyComputedValueKind::AdvancedLayout(kind) => {
            ComputedValueDiscriminant::AdvancedLayout(kind)
        }
        PropertyComputedValueKind::BorderStyleKeyword => ComputedValueDiscriminant::BorderStyle,
        PropertyComputedValueKind::OutlineStyleKeyword => ComputedValueDiscriminant::OutlineStyle,
        PropertyComputedValueKind::TextDecorationLineKeyword => {
            ComputedValueDiscriminant::TextDecorationLine
        }
        PropertyComputedValueKind::TextDecorationColor => {
            ComputedValueDiscriminant::TextDecorationColor
        }
        PropertyComputedValueKind::TextDecorationStyle => {
            ComputedValueDiscriminant::TextDecorationStyle
        }
        PropertyComputedValueKind::TextDecorationThickness => {
            ComputedValueDiscriminant::TextDecorationThickness
        }
        PropertyComputedValueKind::TextUnderlinePosition => {
            ComputedValueDiscriminant::TextUnderlinePosition
        }
        PropertyComputedValueKind::FontFamily => ComputedValueDiscriminant::FontFamily,
        PropertyComputedValueKind::FontStyle => ComputedValueDiscriminant::FontStyle,
        PropertyComputedValueKind::FontWeight => ComputedValueDiscriminant::FontWeight,
        PropertyComputedValueKind::LineHeight => ComputedValueDiscriminant::LineHeight,
        PropertyComputedValueKind::OverflowWrap => ComputedValueDiscriminant::OverflowWrap,
        PropertyComputedValueKind::TextAlign => ComputedValueDiscriminant::TextAlign,
        PropertyComputedValueKind::VerticalAlign => ComputedValueDiscriminant::VerticalAlign,
        PropertyComputedValueKind::TextTransform => ComputedValueDiscriminant::TextTransform,
        PropertyComputedValueKind::WhiteSpace => ComputedValueDiscriminant::WhiteSpace,
        PropertyComputedValueKind::WordBreak => ComputedValueDiscriminant::WordBreak,
        PropertyComputedValueKind::AbsoluteColor => ComputedValueDiscriminant::Color,
        PropertyComputedValueKind::DisplayKeyword => ComputedValueDiscriminant::Display,
        PropertyComputedValueKind::OverflowKeyword => ComputedValueDiscriminant::Overflow,
        PropertyComputedValueKind::PositionKeyword => ComputedValueDiscriminant::Position,
        PropertyComputedValueKind::FloatKeyword => ComputedValueDiscriminant::Float,
        PropertyComputedValueKind::ClearKeyword => ComputedValueDiscriminant::Clear,
        PropertyComputedValueKind::BreakBetweenKeyword => ComputedValueDiscriminant::BreakBetween,
        PropertyComputedValueKind::BreakInsideKeyword => ComputedValueDiscriminant::BreakInside,
        PropertyComputedValueKind::ZIndex => ComputedValueDiscriminant::ZIndex,
        PropertyComputedValueKind::AbsoluteLength => ComputedValueDiscriminant::Length,
        PropertyComputedValueKind::LengthPercentageOrAuto => {
            ComputedValueDiscriminant::LengthPercentageOrAuto
        }
        PropertyComputedValueKind::LengthPercentageOrNone => {
            ComputedValueDiscriminant::LengthPercentageOrNone
        }
    }
}

fn outline_style_keyword(style: OutlineStyle) -> &'static str {
    match style {
        OutlineStyle::None => "none",
        OutlineStyle::Solid => "solid",
    }
}

fn normalize_position(keyword: crate::SpecifiedPositionKeyword) -> Position {
    match keyword {
        crate::SpecifiedPositionKeyword::Static => Position::Static,
        crate::SpecifiedPositionKeyword::Relative => Position::Relative,
        crate::SpecifiedPositionKeyword::Absolute => Position::Absolute,
        crate::SpecifiedPositionKeyword::Fixed => Position::Fixed,
        crate::SpecifiedPositionKeyword::Sticky => Position::Sticky,
    }
}

fn normalize_overflow(keyword: crate::SpecifiedOverflowKeyword) -> Overflow {
    match keyword {
        crate::SpecifiedOverflowKeyword::Visible => Overflow::Visible,
        crate::SpecifiedOverflowKeyword::Hidden => Overflow::Hidden,
        crate::SpecifiedOverflowKeyword::Clip => Overflow::Clip,
        crate::SpecifiedOverflowKeyword::Scroll => Overflow::Scroll,
        crate::SpecifiedOverflowKeyword::Auto => Overflow::Auto,
    }
}

fn overflow_keyword(overflow: Overflow) -> &'static str {
    match overflow {
        Overflow::Visible => "visible",
        Overflow::Hidden => "hidden",
        Overflow::Clip => "clip",
        Overflow::Scroll => "scroll",
        Overflow::Auto => "auto",
    }
}

fn position_keyword(position: Position) -> &'static str {
    match position {
        Position::Static => "static",
        Position::Relative => "relative",
        Position::Absolute => "absolute",
        Position::Fixed => "fixed",
        Position::Sticky => "sticky",
    }
}

fn z_index_debug_label(z_index: ZIndex) -> String {
    match z_index {
        ZIndex::Auto => "auto".to_string(),
        ZIndex::Integer(value) => value.to_string(),
    }
}

fn format_length_percentage(value: LengthPercentage) -> String {
    match value {
        LengthPercentage::Length(length) => format_length(length),
        LengthPercentage::Percentage(percentage) => format!("{}%", percentage.percent()),
    }
}
