use std::collections::BTreeMap;

use crate::{
    PropertyId, property_registry,
    values::{
        BorderStyle, BreakBetween, Display, Length, LengthPercentage, OutlineStyle, Overflow,
        Position, ZIndex,
    },
};

use super::{
    style::{BorderEdges, BorderSide, BoxMetrics, ComputedStyle, ComputedStyleBuildError, Outline},
    value::{ComputedValue, computed_value_discriminant},
};

/// Deterministic builder for total computed-style assembly.
///
/// This is the invariant gate that keeps grouped runtime fields lossless over
/// the supported property table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComputedStyleBuilder {
    entries: BTreeMap<PropertyId, ComputedValue>,
    viewport_mask: u128,
}

impl ComputedStyleBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub(super) fn mark_viewport(&mut self, property: PropertyId) {
        self.viewport_mask |= 1u128 << property.as_index();
    }

    pub(super) fn computed_font_size(&self) -> Length {
        expect_length(&self.entries, PropertyId::FontSize)
    }

    pub(super) fn depends_on_viewport(&self, property: PropertyId) -> bool {
        self.viewport_mask & (1u128 << property.as_index()) != 0
    }

    pub fn record(
        &mut self,
        property: PropertyId,
        value: ComputedValue,
    ) -> Result<(), ComputedStyleBuildError> {
        let actual = value.discriminant();
        let expected = property.metadata().computed_value;
        if actual != computed_value_discriminant(expected) {
            return Err(ComputedStyleBuildError::ValueKindMismatch {
                property,
                expected,
                actual,
            });
        }

        if self.entries.insert(property, value).is_some() {
            return Err(ComputedStyleBuildError::DuplicateProperty { property });
        }

        Ok(())
    }

    pub fn build(self) -> Result<ComputedStyle, ComputedStyleBuildError> {
        let missing_properties = property_registry()
            .ids()
            .filter(|property| !self.entries.contains_key(property))
            .collect::<Vec<_>>();
        if !missing_properties.is_empty() {
            return Err(ComputedStyleBuildError::MissingProperties { missing_properties });
        }

        let color = match self.entries[&PropertyId::Color] {
            ComputedValue::Color(color) => color,
            ComputedValue::CurrentColor => (0, 0, 0, 255),
            _ => unreachable!("color must have its registered computed value kind"),
        };
        let current_color_mask = [
            PropertyId::BackgroundColor,
            PropertyId::OutlineColor,
            PropertyId::BorderTopColor,
            PropertyId::BorderRightColor,
            PropertyId::BorderBottomColor,
            PropertyId::BorderLeftColor,
        ]
        .into_iter()
        .filter(|property| self.entries[property] == ComputedValue::CurrentColor)
        .fold(0, |mask, property| mask | (1 << property.as_index()));

        let border_edges = BorderEdges {
            top: border_side(
                &self.entries,
                PropertyId::BorderTopWidth,
                PropertyId::BorderTopStyle,
                PropertyId::BorderTopColor,
                color,
            ),
            right: border_side(
                &self.entries,
                PropertyId::BorderRightWidth,
                PropertyId::BorderRightStyle,
                PropertyId::BorderRightColor,
                color,
            ),
            bottom: border_side(
                &self.entries,
                PropertyId::BorderBottomWidth,
                PropertyId::BorderBottomStyle,
                PropertyId::BorderBottomColor,
                color,
            ),
            left: border_side(
                &self.entries,
                PropertyId::BorderLeftWidth,
                PropertyId::BorderLeftStyle,
                PropertyId::BorderLeftColor,
                color,
            ),
        };

        let ComputedValue::Float(float) = self.entries[&PropertyId::Float] else {
            unreachable!("float must have its registered computed value kind");
        };
        let ComputedValue::Clear(clear) = self.entries[&PropertyId::Clear] else {
            unreachable!("clear must have its registered computed value kind");
        };
        let ComputedValue::BreakInside(break_inside) = self.entries[&PropertyId::BreakInside]
        else {
            unreachable!("break-inside must have its registered computed value kind");
        };

        let ComputedValue::FontFamily(font_family) = self.entries[&PropertyId::FontFamily].clone()
        else {
            unreachable!("font-family must have its registered computed value kind");
        };
        let ComputedValue::FontStyle(font_style) = self.entries[&PropertyId::FontStyle] else {
            unreachable!("font-style must have its registered computed value kind");
        };
        let ComputedValue::FontWeight(font_weight) = self.entries[&PropertyId::FontWeight] else {
            unreachable!("font-weight must have its registered computed value kind");
        };
        let ComputedValue::LineHeight(line_height) = self.entries[&PropertyId::LineHeight] else {
            unreachable!("line-height must have its registered computed value kind");
        };
        let ComputedValue::OverflowWrap(overflow_wrap) = self.entries[&PropertyId::OverflowWrap]
        else {
            unreachable!("overflow-wrap must have its registered computed value kind");
        };
        let ComputedValue::TextAlign(text_align) = self.entries[&PropertyId::TextAlign] else {
            unreachable!("text-align must have its registered computed value kind");
        };
        let ComputedValue::VerticalAlign(vertical_align) = self.entries[&PropertyId::VerticalAlign]
        else {
            unreachable!("vertical-align must have its registered computed value kind");
        };
        let ComputedValue::TextTransform(text_transform) = self.entries[&PropertyId::TextTransform]
        else {
            unreachable!("text-transform must have its registered computed value kind");
        };
        let ComputedValue::WhiteSpace(white_space) = self.entries[&PropertyId::WhiteSpace] else {
            unreachable!("white-space must have its registered computed value kind");
        };
        let ComputedValue::WordBreak(word_break) = self.entries[&PropertyId::WordBreak] else {
            unreachable!("word-break must have its registered computed value kind");
        };

        let ComputedValue::TextDecorationLine(text_decoration_line) =
            self.entries[&PropertyId::TextDecorationLine]
        else {
            unreachable!("text-decoration-line must have its registered computed value kind");
        };
        let ComputedValue::TextDecorationColor(text_decoration_color) =
            self.entries[&PropertyId::TextDecorationColor]
        else {
            unreachable!("text-decoration-color must have its registered computed value kind");
        };
        let ComputedValue::TextDecorationStyle(text_decoration_style) =
            self.entries[&PropertyId::TextDecorationStyle]
        else {
            unreachable!("text-decoration-style must have its registered computed value kind");
        };
        let ComputedValue::TextDecorationThickness(text_decoration_thickness) =
            self.entries[&PropertyId::TextDecorationThickness]
        else {
            unreachable!("text-decoration-thickness must have its registered computed value kind");
        };
        let ComputedValue::TextUnderlinePosition(text_underline_position) =
            self.entries[&PropertyId::TextUnderlinePosition]
        else {
            unreachable!("text-underline-position must have its registered computed value kind");
        };

        let mut style = ComputedStyle {
            advanced_layout: None,
            visual: None,
            current_color_mask,
            viewport_mask: self.viewport_mask,
            image_ratio: None,
            image_hint_axes: [false; 2],
            color,
            background_color: expect_color(&self.entries, PropertyId::BackgroundColor, color),
            font_size: self.computed_font_size(),
            font_family,
            font_style,
            font_weight,
            line_height,
            overflow_wrap,
            text_align,
            vertical_align,
            text_transform,
            white_space,
            word_break,

            box_metrics: BoxMetrics {
                margin_top: expect_px(&self.entries, PropertyId::MarginTop),
                margin_right: expect_px(&self.entries, PropertyId::MarginRight),
                margin_bottom: expect_px(&self.entries, PropertyId::MarginBottom),
                margin_left: expect_px(&self.entries, PropertyId::MarginLeft),
                padding_top: expect_px(&self.entries, PropertyId::PaddingTop),
                padding_right: expect_px(&self.entries, PropertyId::PaddingRight),
                padding_bottom: expect_px(&self.entries, PropertyId::PaddingBottom),
                padding_left: expect_px(&self.entries, PropertyId::PaddingLeft),
                border_top: border_edges.top.computed_width_contribution(),
                border_right: border_edges.right.computed_width_contribution(),
                border_bottom: border_edges.bottom.computed_width_contribution(),
                border_left: border_edges.left.computed_width_contribution(),
            },
            border_edges,
            outline: Outline {
                width: expect_px(&self.entries, PropertyId::OutlineWidth),
                style: expect_outline_style(&self.entries, PropertyId::OutlineStyle),
                color: expect_color(&self.entries, PropertyId::OutlineColor, color),
            },
            display: expect_display(&self.entries, PropertyId::Display),
            overflow: expect_overflow(&self.entries, PropertyId::Overflow),
            position: expect_position(&self.entries, PropertyId::Position),
            top: expect_length_percentage_or_auto(&self.entries, PropertyId::Top),
            right: expect_length_percentage_or_auto(&self.entries, PropertyId::Right),
            bottom: expect_length_percentage_or_auto(&self.entries, PropertyId::Bottom),
            left: expect_length_percentage_or_auto(&self.entries, PropertyId::Left),
            float,
            clear,
            break_before: expect_break_between(&self.entries, PropertyId::BreakBefore),
            break_after: expect_break_between(&self.entries, PropertyId::BreakAfter),
            break_inside,
            z_index: expect_z_index(&self.entries, PropertyId::ZIndex),
            text_decoration_line,
            text_decoration_color,
            text_decoration_style,
            text_decoration_thickness,
            text_underline_position,
            text_underline_offset: expect_length_percentage_or_auto(
                &self.entries,
                PropertyId::TextUnderlineOffset,
            ),
            width: expect_length_percentage_or_auto(&self.entries, PropertyId::Width),
            height: expect_length_percentage_or_auto(&self.entries, PropertyId::Height),
            min_width: expect_length_percentage_or_auto(&self.entries, PropertyId::MinWidth),
            max_width: expect_length_percentage_or_none(&self.entries, PropertyId::MaxWidth),
        };
        let mut advanced_layout = Vec::new();
        let mut visual = Vec::new();
        for (property, value) in self.entries {
            match value {
                ComputedValue::AdvancedLayout(value) => {
                    let crate::InitialStyleValue::AdvancedLayout(initial) =
                        property.initial_value()
                    else {
                        unreachable!("advanced layout value must match the registry");
                    };
                    if value != initial.into() {
                        advanced_layout.push((property, value));
                    }
                }
                ComputedValue::Visual(value) if value != value.kind().initial_value() => {
                    visual.push((property, value));
                }
                _ => {}
            }
        }
        if !advanced_layout.is_empty() {
            style.advanced_layout = Some(advanced_layout.into());
        }
        if !visual.is_empty() {
            style.visual = Some(visual.into());
        }
        Ok(style)
    }
}

fn border_side(
    entries: &BTreeMap<PropertyId, ComputedValue>,
    width: PropertyId,
    style: PropertyId,
    color: PropertyId,
    element_color: (u8, u8, u8, u8),
) -> BorderSide {
    BorderSide {
        width: expect_px(entries, width),
        style: expect_border_style(entries, style),
        color: expect_color(entries, color, element_color),
    }
}

fn expect_outline_style(
    entries: &BTreeMap<PropertyId, ComputedValue>,
    property: PropertyId,
) -> OutlineStyle {
    match entries.get(&property).cloned() {
        Some(ComputedValue::OutlineStyle(style)) => style,
        Some(other) => unreachable!(
            "property '{}' expected outline-style computed value, got {:?}",
            property.name(),
            other.discriminant()
        ),
        None => unreachable!(
            "property '{}' missing after completeness check",
            property.name()
        ),
    }
}

fn expect_border_style(
    entries: &BTreeMap<PropertyId, ComputedValue>,
    property: PropertyId,
) -> BorderStyle {
    match entries.get(&property).cloned() {
        Some(ComputedValue::BorderStyle(style)) => style,
        Some(other) => unreachable!(
            "property '{}' expected border-style computed value, got {:?}",
            property.name(),
            other.discriminant()
        ),
        None => unreachable!(
            "property '{}' missing after completeness check",
            property.name()
        ),
    }
}

fn expect_color(
    entries: &BTreeMap<PropertyId, ComputedValue>,
    property: PropertyId,
    element_color: (u8, u8, u8, u8),
) -> (u8, u8, u8, u8) {
    match entries.get(&property).cloned() {
        Some(ComputedValue::Color(color)) => color,
        Some(ComputedValue::CurrentColor) => element_color,
        Some(other) => unreachable!(
            "property '{}' expected color computed value, got {:?}",
            property.name(),
            other.discriminant()
        ),
        None => unreachable!(
            "property '{}' missing after completeness check",
            property.name()
        ),
    }
}

fn expect_display(entries: &BTreeMap<PropertyId, ComputedValue>, property: PropertyId) -> Display {
    match entries.get(&property).cloned() {
        Some(ComputedValue::Display(display)) => display,
        Some(other) => unreachable!(
            "property '{}' expected display computed value, got {:?}",
            property.name(),
            other.discriminant()
        ),
        None => unreachable!(
            "property '{}' missing after completeness check",
            property.name()
        ),
    }
}

fn expect_overflow(
    entries: &BTreeMap<PropertyId, ComputedValue>,
    property: PropertyId,
) -> Overflow {
    match entries.get(&property).cloned() {
        Some(ComputedValue::Overflow(overflow)) => overflow,
        Some(other) => unreachable!(
            "property '{}' expected overflow computed value, got {:?}",
            property.name(),
            other.discriminant()
        ),
        None => unreachable!(
            "property '{}' missing after completeness check",
            property.name()
        ),
    }
}

fn expect_position(
    entries: &BTreeMap<PropertyId, ComputedValue>,
    property: PropertyId,
) -> Position {
    match entries.get(&property).cloned() {
        Some(ComputedValue::Position(position)) => position,
        Some(other) => unreachable!(
            "property '{}' expected position computed value, got {:?}",
            property.name(),
            other.discriminant()
        ),
        None => unreachable!(
            "property '{}' missing after completeness check",
            property.name()
        ),
    }
}

fn expect_break_between(
    entries: &BTreeMap<PropertyId, ComputedValue>,
    property: PropertyId,
) -> BreakBetween {
    let ComputedValue::BreakBetween(value) = entries[&property] else {
        unreachable!(
            "{} must have its registered computed value kind",
            property.name()
        );
    };
    value
}

fn expect_z_index(entries: &BTreeMap<PropertyId, ComputedValue>, property: PropertyId) -> ZIndex {
    match entries.get(&property).cloned() {
        Some(ComputedValue::ZIndex(z_index)) => z_index,
        Some(other) => unreachable!(
            "property '{}' expected z-index computed value, got {:?}",
            property.name(),
            other.discriminant()
        ),
        None => unreachable!(
            "property '{}' missing after completeness check",
            property.name()
        ),
    }
}

fn expect_length(entries: &BTreeMap<PropertyId, ComputedValue>, property: PropertyId) -> Length {
    match entries.get(&property).cloned() {
        Some(ComputedValue::Length(length)) => length,
        Some(other) => unreachable!(
            "property '{}' expected length computed value, got {:?}",
            property.name(),
            other.discriminant()
        ),
        None => unreachable!(
            "property '{}' missing after completeness check",
            property.name()
        ),
    }
}

fn expect_px(entries: &BTreeMap<PropertyId, ComputedValue>, property: PropertyId) -> f32 {
    match expect_length(entries, property) {
        Length::Px(px) => px,
    }
}

fn expect_length_percentage_or_auto(
    entries: &BTreeMap<PropertyId, ComputedValue>,
    property: PropertyId,
) -> Option<LengthPercentage> {
    match entries.get(&property).cloned() {
        Some(ComputedValue::LengthPercentageOrAuto(value)) => value,
        Some(other) => unreachable!(
            "property '{}' expected length-percentage-or-auto computed value, got {:?}",
            property.name(),
            other.discriminant()
        ),
        None => unreachable!(
            "property '{}' missing after completeness check",
            property.name()
        ),
    }
}

fn expect_length_percentage_or_none(
    entries: &BTreeMap<PropertyId, ComputedValue>,
    property: PropertyId,
) -> Option<LengthPercentage> {
    match entries.get(&property).cloned() {
        Some(ComputedValue::LengthPercentageOrNone(value)) => value,
        Some(other) => unreachable!(
            "property '{}' expected length-percentage-or-none computed value, got {:?}",
            property.name(),
            other.discriminant()
        ),
        None => unreachable!(
            "property '{}' missing after completeness check",
            property.name()
        ),
    }
}
