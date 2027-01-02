use crate::values::visual::ComputedVisualValue;
use crate::values::{AdvancedLayoutValue, ColumnRuleStyle, ComputedAdvancedLayoutValue};
use std::fmt::Write;
use std::sync::Arc;

use crate::{
    PropertyComputedValueKind, PropertyId,
    cascade::ResolvedStyle,
    property_registry,
    values::{
        BorderStyle, BreakBetween, BreakInside, Clear, Display, Float, Length, LengthPercentage,
        OutlineStyle, Overflow, Position, TextDecorationColor, TextDecorationLines,
        TextDecorationStyle, TextDecorationThickness, TextUnderlinePosition, ZIndex,
    },
    values::{
        FontFamilyList, FontStyle, FontWeight, LineHeight, OverflowWrap, TextAlign, TextTransform,
        VerticalAlign, WhiteSpace, WordBreak,
    },
};

use super::{
    builder::ComputedStyleBuilder,
    document::{ComputedStyleResolutionError, compute_style_from_resolved_style},
    value::{ComputedValue, ComputedValueDiscriminant},
};

/// Runtime grouping for the current box-side computed lengths.
///
/// This grouping is allowed for downstream ergonomics, but it must remain a
/// lossless materialization of the supported per-property computed values in
/// `PropertyId::ALL`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxMetrics {
    // Margins in CSS px
    pub margin_top: f32,
    pub margin_right: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,

    // Padding in CSS px
    pub padding_top: f32,
    pub padding_right: f32,
    pub padding_bottom: f32,
    pub padding_left: f32,

    // Computed border contribution in CSS px for the supported subset. This
    // is a lossless computed-style projection, not layout-owned used geometry.
    pub border_top: f32,
    pub border_right: f32,
    pub border_bottom: f32,
    pub border_left: f32,
}

impl BoxMetrics {
    pub fn zero() -> Self {
        Self::default()
    }
}

/// Computed physical border data for the current supported subset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderEdges {
    pub top: BorderSide,
    pub right: BorderSide,
    pub bottom: BorderSide,
    pub left: BorderSide,
}

impl BorderEdges {
    pub fn zero() -> Self {
        Self {
            top: BorderSide::none(),
            right: BorderSide::none(),
            bottom: BorderSide::none(),
            left: BorderSide::none(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderSide {
    pub width: f32,
    pub style: BorderStyle,
    pub color: (u8, u8, u8, u8),
}

impl BorderSide {
    pub fn none() -> Self {
        Self {
            width: 0.0,
            style: BorderStyle::None,
            color: (0, 0, 0, 0),
        }
    }

    /// Returns the computed border width contribution for the current
    /// supported physical border styles.
    ///
    /// This remains a computed-style projection for layout and paint
    /// consumers. Full used-value resolution belongs to layout.
    pub fn computed_width_contribution(self) -> f32 {
        if self.has_computed_width_contribution() {
            self.width
        } else {
            0.0
        }
    }

    pub fn has_computed_width_contribution(self) -> bool {
        self.width > 0.0 && self.style.has_width()
    }

    pub fn is_paint_visible(self) -> bool {
        self.has_computed_width_contribution() && self.color.3 > 0
    }
}

/// Computed outline data for the current supported rectangular subset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline {
    pub width: f32,
    pub style: OutlineStyle,
    pub color: (u8, u8, u8, u8),
}

impl Outline {
    pub fn none() -> Self {
        Self {
            width: 0.0,
            style: OutlineStyle::None,
            color: (0, 0, 0, 0),
        }
    }

    pub fn has_computed_width_contribution(self) -> bool {
        self.width > 0.0 && matches!(self.style, OutlineStyle::Solid)
    }

    pub fn is_paint_visible(self) -> bool {
        self.has_computed_width_contribution() && self.color.3 > 0
    }
}

/// Total computed style for the current supported property subset.
///
/// Some runtime fields are grouped for consumer ergonomics, such as
/// `box_metrics`, but the grouped representation must remain lossless over the
/// one-value-per-property contract enforced by `ComputedStyleBuilder`.
#[derive(Clone, Debug, PartialEq)]
pub struct ComputedStyle {
    // The sorted slice stores properties whose values differ from their registry defaults.
    pub(super) advanced_layout: Option<Arc<[(PropertyId, ComputedAdvancedLayoutValue)]>>,
    pub(super) visual: Option<Arc<[(PropertyId, ComputedVisualValue)]>>,
    pub(super) current_color_mask: u32,
    pub(super) viewport_mask: u128,
    pub(super) image_ratio: Option<[u32; 2]>,
    pub(super) image_hint_axes: [bool; 2],
    /// Inherited by default. Initial: black.
    pub(super) color: (u8, u8, u8, u8),

    /// Not inherited. Initial: transparent.
    pub(super) background_color: (u8, u8, u8, u8),

    /// Inherited. We'll treat this as `px` only for now.
    /// Initial: 16px.
    pub(super) font_size: Length,
    pub(super) font_family: FontFamilyList,
    pub(super) font_style: FontStyle,
    pub(super) font_weight: FontWeight,
    pub(super) line_height: LineHeight,
    pub(super) overflow_wrap: OverflowWrap,
    pub(super) text_align: TextAlign,
    pub(super) vertical_align: VerticalAlign,
    pub(super) text_transform: TextTransform,
    pub(super) white_space: WhiteSpace,
    pub(super) word_break: WordBreak,

    /// Grouped runtime projection of margin/padding properties.
    ///
    /// This is an ergonomic view over individual property entries, not a
    /// second source of truth.
    pub(super) box_metrics: BoxMetrics,

    /// Border sides retain normalized widths for single-property updates. Accessors
    /// return the computed width after the style suppresses none/hidden edges.
    pub(super) border_edges: BorderEdges,

    /// Computed outline for the supported paint-only rectangular subset.
    pub(super) outline: Outline,

    /// CSS `display` value.
    ///
    /// The CSS initial value is `inline`. The production structured style path
    /// preserves the cascaded value except for HTML audio with no UI,
    /// whose computed display is none. The legacy `build_style_tree()` compatibility API applies handwritten
    /// per-element display defaults.
    pub(super) display: Display,

    /// CSS `overflow` shorthand keyword after computed-value resolution.
    pub(super) overflow: Overflow,

    /// CSS `position` keyword after computed-value resolution.
    pub(super) position: Position,

    // Physical insets preserve percentages and represent `auto` as None.
    pub(super) top: Option<LengthPercentage>,
    pub(super) right: Option<LengthPercentage>,
    pub(super) bottom: Option<LengthPercentage>,
    pub(super) left: Option<LengthPercentage>,

    pub(super) float: Float,
    pub(super) clear: Clear,
    pub(super) break_before: BreakBetween,
    pub(super) break_after: BreakBetween,
    pub(super) break_inside: BreakInside,

    /// CSS `z-index` value after computed-value resolution.
    pub(super) z_index: ZIndex,

    /// CSS `text-decoration-line` keyword for the supported underline subset.
    pub(super) text_decoration_line: TextDecorationLines,
    pub(super) text_decoration_color: TextDecorationColor,
    pub(super) text_decoration_style: TextDecorationStyle,
    pub(super) text_decoration_thickness: TextDecorationThickness,
    pub(super) text_underline_position: TextUnderlinePosition,
    pub(super) text_underline_offset: Option<LengthPercentage>,

    /// Optional width property. Not inherited. `None` represents `auto`.
    pub(super) width: Option<LengthPercentage>,
    pub(super) height: Option<LengthPercentage>,

    /// `None` represents the current `auto` contract for `min-width`.
    pub(super) min_width: Option<LengthPercentage>,
    /// `None` represents the current `none` contract for `max-width`.
    pub(super) max_width: Option<LengthPercentage>,
}

const _: () = assert!(PropertyId::ALL.len() <= u128::BITS as usize);

impl ComputedStyle {
    /// Effective dependency after cascade, inheritance and defaulting.
    pub fn depends_on_viewport(&self, property: PropertyId) -> bool {
        self.viewport_mask & (1u128 << property.as_index()) != 0
    }

    /// Non-inherited HTML auto-ratio candidate, independent of axis winners.
    pub fn image_ratio(&self) -> Option<[u32; 2]> {
        self.image_ratio
    }

    pub fn image_hint_axes(&self) -> [bool; 2] {
        self.image_hint_axes
    }

    pub fn initial() -> Self {
        Self::try_initial().unwrap_or_else(|error| {
            panic!(
                "CSS engine invariant violated while constructing the registry-derived initial computed style: {error}"
            )
        })
    }

    pub(crate) fn try_initial() -> Result<Self, ComputedStyleBuildError> {
        let mut builder = ComputedStyleBuilder::new();
        for property in property_registry().ids() {
            builder.record(property, ComputedValue::from_initial(property))?;
        }
        builder.build()
    }

    /// Assembles a total computed style from the structured cascade output.
    ///
    /// Invalid supported declarations are expected to have been rejected before
    /// winner resolution according to property metadata. This method consumes
    /// only parsed winners, inherited values from the parent computed style,
    /// and property initial/default tokens.
    pub fn from_resolved_style(
        resolved_style: &ResolvedStyle,
        parent_style: Option<&ComputedStyle>,
    ) -> Result<Self, ComputedStyleResolutionError> {
        compute_style_from_resolved_style(resolved_style, parent_style)
    }

    /// Returns the computed text color as canonical RGBA channels.
    pub fn color(&self) -> (u8, u8, u8, u8) {
        self.color
    }

    /// Returns the computed background color as canonical RGBA channels.
    pub fn background_color(&self) -> (u8, u8, u8, u8) {
        self.background_color
    }

    /// Returns the computed font size in canonical CSS px.
    pub fn font_size(&self) -> Length {
        self.font_size
    }

    pub fn font_families(&self) -> &[crate::values::FontFamily] {
        self.font_family.as_slice()
    }

    pub fn font_style(&self) -> FontStyle {
        self.font_style
    }

    pub fn font_weight(&self) -> FontWeight {
        self.font_weight
    }

    pub fn line_height(&self) -> LineHeight {
        self.line_height
    }

    pub fn overflow_wrap(&self) -> OverflowWrap {
        self.overflow_wrap
    }

    pub fn text_align(&self) -> TextAlign {
        self.text_align
    }

    pub fn vertical_align(&self) -> VerticalAlign {
        self.vertical_align
    }

    pub fn text_transform(&self) -> TextTransform {
        self.text_transform
    }

    pub fn white_space(&self) -> WhiteSpace {
        self.white_space
    }

    pub fn word_break(&self) -> WordBreak {
        self.word_break
    }

    /// Returns grouped box metrics for layout and paint consumers.
    ///
    /// The returned grouping is a lossless runtime projection over supported
    /// margin and padding properties.
    pub fn box_metrics(&self) -> BoxMetrics {
        self.box_metrics
    }

    pub fn border_edges(&self) -> BorderEdges {
        let BorderEdges {
            top,
            right,
            bottom,
            left,
        } = self.border_edges;
        let computed = |side: BorderSide| BorderSide {
            width: side.computed_width_contribution(),
            ..side
        };
        BorderEdges {
            top: computed(top),
            right: computed(right),
            bottom: computed(bottom),
            left: computed(left),
        }
    }

    pub fn outline(&self) -> Outline {
        self.outline
    }

    /// Returns the computed display keyword.
    pub fn display(&self) -> Display {
        self.display
    }

    /// Returns the computed `overflow` shorthand keyword.
    pub fn overflow(&self) -> Overflow {
        self.overflow
    }

    /// Returns the computed `position` keyword.
    pub fn position(&self) -> Position {
        self.position
    }

    /// Returns the computed `top` inset. `None` represents `auto`.
    pub fn top(&self) -> Option<LengthPercentage> {
        self.top
    }

    /// Returns the computed `right` inset. `None` represents `auto`.
    pub fn right(&self) -> Option<LengthPercentage> {
        self.right
    }

    /// Returns the computed `bottom` inset. `None` represents `auto`.
    pub fn bottom(&self) -> Option<LengthPercentage> {
        self.bottom
    }

    /// Returns the computed `left` inset. `None` represents `auto`.
    pub fn left(&self) -> Option<LengthPercentage> {
        self.left
    }

    pub fn float(&self) -> Float {
        self.float
    }

    pub fn clear(&self) -> Clear {
        self.clear
    }

    pub fn break_before(&self) -> BreakBetween {
        self.break_before
    }

    pub fn break_after(&self) -> BreakBetween {
        self.break_after
    }

    pub fn break_inside(&self) -> BreakInside {
        self.break_inside
    }

    pub(super) fn compute_box_placement(
        &mut self,
        parent: Option<&Self>,
        is_document_element: bool,
    ) {
        let out_of_flow = matches!(self.position, Position::Absolute | Position::Fixed);
        let parent_establishes_advanced_layout = parent.is_some_and(|style| {
            matches!(
                style.display,
                Display::Flex | Display::InlineFlex | Display::Grid | Display::InlineGrid
            )
        });

        // CSS Display §2.7 transforms the advanced display value before it can
        // be inherited or consumed by Layout.
        if out_of_flow
            || self.float != Float::None
            || is_document_element
            || parent_establishes_advanced_layout
        {
            self.display = match self.display {
                Display::InlineFlex => Display::Flex,
                Display::InlineGrid => Display::Grid,
                Display::InlineTable => Display::Table,
                Display::TableRowGroup
                | Display::TableHeaderGroup
                | Display::TableFooterGroup
                | Display::TableRow
                | Display::TableColumnGroup
                | Display::TableColumn
                | Display::TableCell
                | Display::TableCaption => Display::Block,
                display => display,
            };
        }

        // CSS 2.2 §9.7 suppresses floats on absolutely positioned boxes.
        if self.display != Display::None && out_of_flow {
            self.float = Float::None;
        }
    }

    /// Returns the computed `z-index` value.
    pub fn z_index(&self) -> ZIndex {
        self.z_index
    }

    /// Returns the computed `text-decoration-line` keyword set.
    pub fn text_decoration_line(&self) -> TextDecorationLines {
        self.text_decoration_line
    }

    /// The used color of lines originating here, including `currentcolor`.
    pub fn text_decoration_color(&self) -> (u8, u8, u8, u8) {
        match self.text_decoration_color {
            TextDecorationColor::CurrentColor => self.color(),
            TextDecorationColor::Rgba(color) => color,
        }
    }

    pub fn text_decoration_style(&self) -> TextDecorationStyle {
        self.text_decoration_style
    }

    pub fn text_decoration_thickness(&self) -> TextDecorationThickness {
        self.text_decoration_thickness
    }

    pub fn text_underline_offset(&self) -> Option<LengthPercentage> {
        self.text_underline_offset
    }

    pub fn text_underline_position(&self) -> TextUnderlinePosition {
        self.text_underline_position
    }

    /// Returns the computed `width`; `None` represents `auto`.
    pub fn width(&self) -> Option<LengthPercentage> {
        self.width
    }

    /// Returns the computed `height`; `None` represents `auto`.
    pub fn height(&self) -> Option<LengthPercentage> {
        self.height
    }

    /// Returns the computed `min-width`; `None` represents `auto`.
    pub fn min_width(&self) -> Option<LengthPercentage> {
        self.min_width
    }

    /// Returns the computed `max-width`; `None` represents `none`.
    pub fn max_width(&self) -> Option<LengthPercentage> {
        self.max_width
    }

    /// Returns a copy of this style with one computed property replaced.
    ///
    /// This keeps ad hoc updates behind the same property-kind and totality
    /// checks as normal assembly. Runtime code should prefer constructing
    /// styles through `ComputedStyleBuilder`; this helper exists for focused
    /// tests and bridge code that need to tweak a single property without
    /// exposing public field mutation.
    pub fn with_property(
        &self,
        property: PropertyId,
        value: ComputedValue,
    ) -> Result<Self, ComputedStyleBuildError> {
        let mut builder = ComputedStyleBuilder::new();
        for entry in self.entries() {
            if entry.property() != property {
                let property = entry.property();
                // Keep the normalized width when changing the rule style.
                let value = match property {
                    PropertyId::ColumnRuleWidth => self.advanced_layout_value(property),
                    PropertyId::BorderTopWidth => {
                        ComputedValue::Length(Length::Px(self.border_edges.top.width))
                    }
                    PropertyId::BorderRightWidth => {
                        ComputedValue::Length(Length::Px(self.border_edges.right.width))
                    }
                    PropertyId::BorderBottomWidth => {
                        ComputedValue::Length(Length::Px(self.border_edges.bottom.width))
                    }
                    PropertyId::BorderLeftWidth => {
                        ComputedValue::Length(Length::Px(self.border_edges.left.width))
                    }
                    _ => entry.into_value(),
                };
                builder.record(property, value)?;
            }
        }
        builder.record(property, value)?;
        let mut updated = builder.build()?;
        updated.image_ratio = self.image_ratio;
        updated.viewport_mask = self.viewport_mask & !(1u128 << property.as_index());
        updated.image_hint_axes = self.image_hint_axes;
        match property {
            PropertyId::Width => updated.image_hint_axes[0] = false,
            PropertyId::Height => updated.image_hint_axes[1] = false,
            _ => {}
        }
        Ok(updated)
    }

    /// Returns the computed entry for one supported property.
    ///
    /// `ComputedStyle` is total by contract, so every `PropertyId` always
    /// resolves to exactly one typed computed value.
    pub fn get(&self, property: PropertyId) -> ComputedStyleEntry {
        let value = match property {
            PropertyId::BackgroundColor => self.color_entry(property, self.background_color),
            PropertyId::BorderBottomColor => {
                self.color_entry(property, self.border_edges.bottom.color)
            }
            PropertyId::BorderBottomStyle => {
                ComputedValue::BorderStyle(self.border_edges.bottom.style)
            }
            PropertyId::BorderBottomWidth => ComputedValue::Length(Length::Px(
                self.border_edges.bottom.computed_width_contribution(),
            )),
            PropertyId::BorderLeftColor => self.color_entry(property, self.border_edges.left.color),
            PropertyId::BorderLeftStyle => ComputedValue::BorderStyle(self.border_edges.left.style),
            PropertyId::BorderLeftWidth => ComputedValue::Length(Length::Px(
                self.border_edges.left.computed_width_contribution(),
            )),
            PropertyId::BorderRightColor => {
                self.color_entry(property, self.border_edges.right.color)
            }
            PropertyId::BorderRightStyle => {
                ComputedValue::BorderStyle(self.border_edges.right.style)
            }
            PropertyId::BorderRightWidth => ComputedValue::Length(Length::Px(
                self.border_edges.right.computed_width_contribution(),
            )),
            PropertyId::BorderTopColor => self.color_entry(property, self.border_edges.top.color),
            PropertyId::BorderTopStyle => ComputedValue::BorderStyle(self.border_edges.top.style),
            PropertyId::BorderTopWidth => ComputedValue::Length(Length::Px(
                self.border_edges.top.computed_width_contribution(),
            )),
            PropertyId::Color => ComputedValue::Color(self.color),
            PropertyId::Display => ComputedValue::Display(self.display),
            PropertyId::FontSize => ComputedValue::Length(self.font_size),
            PropertyId::FontFamily => ComputedValue::FontFamily(self.font_family.clone()),
            PropertyId::FontStyle => ComputedValue::FontStyle(self.font_style),
            PropertyId::FontWeight => ComputedValue::FontWeight(self.font_weight),
            PropertyId::LineHeight => ComputedValue::LineHeight(self.line_height),
            PropertyId::OverflowWrap => ComputedValue::OverflowWrap(self.overflow_wrap),
            PropertyId::TextAlign => ComputedValue::TextAlign(self.text_align),
            PropertyId::VerticalAlign => ComputedValue::VerticalAlign(self.vertical_align),
            PropertyId::TextTransform => ComputedValue::TextTransform(self.text_transform),
            PropertyId::WhiteSpace => ComputedValue::WhiteSpace(self.white_space),
            PropertyId::WordBreak => ComputedValue::WordBreak(self.word_break),

            PropertyId::Height => ComputedValue::LengthPercentageOrAuto(self.height),
            PropertyId::MarginBottom => {
                ComputedValue::Length(Length::Px(self.box_metrics.margin_bottom))
            }
            PropertyId::MarginLeft => {
                ComputedValue::Length(Length::Px(self.box_metrics.margin_left))
            }
            PropertyId::MarginRight => {
                ComputedValue::Length(Length::Px(self.box_metrics.margin_right))
            }
            PropertyId::MarginTop => ComputedValue::Length(Length::Px(self.box_metrics.margin_top)),
            PropertyId::MaxWidth => ComputedValue::LengthPercentageOrNone(self.max_width),
            PropertyId::MinWidth => ComputedValue::LengthPercentageOrAuto(self.min_width),
            PropertyId::Overflow => ComputedValue::Overflow(self.overflow),
            PropertyId::OutlineColor => self.color_entry(property, self.outline.color),
            PropertyId::OutlineStyle => ComputedValue::OutlineStyle(self.outline.style),
            PropertyId::OutlineWidth => ComputedValue::Length(Length::Px(self.outline.width)),
            PropertyId::Position => ComputedValue::Position(self.position),
            PropertyId::Top => ComputedValue::LengthPercentageOrAuto(self.top),
            PropertyId::Right => ComputedValue::LengthPercentageOrAuto(self.right),
            PropertyId::Bottom => ComputedValue::LengthPercentageOrAuto(self.bottom),
            PropertyId::Left => ComputedValue::LengthPercentageOrAuto(self.left),
            PropertyId::Float => ComputedValue::Float(self.float),
            PropertyId::Clear => ComputedValue::Clear(self.clear),
            PropertyId::BreakBefore => ComputedValue::BreakBetween(self.break_before),
            PropertyId::BreakAfter => ComputedValue::BreakBetween(self.break_after),
            PropertyId::BreakInside => ComputedValue::BreakInside(self.break_inside),
            PropertyId::ZIndex => ComputedValue::ZIndex(self.z_index),
            PropertyId::PaddingBottom => {
                ComputedValue::Length(Length::Px(self.box_metrics.padding_bottom))
            }
            PropertyId::PaddingLeft => {
                ComputedValue::Length(Length::Px(self.box_metrics.padding_left))
            }
            PropertyId::PaddingRight => {
                ComputedValue::Length(Length::Px(self.box_metrics.padding_right))
            }
            PropertyId::PaddingTop => {
                ComputedValue::Length(Length::Px(self.box_metrics.padding_top))
            }
            PropertyId::TextDecorationLine => {
                ComputedValue::TextDecorationLine(self.text_decoration_line)
            }
            PropertyId::TextDecorationColor => {
                ComputedValue::TextDecorationColor(self.text_decoration_color)
            }
            PropertyId::TextDecorationStyle => {
                ComputedValue::TextDecorationStyle(self.text_decoration_style)
            }
            PropertyId::TextDecorationThickness => {
                ComputedValue::TextDecorationThickness(self.text_decoration_thickness)
            }
            PropertyId::TextUnderlinePosition => {
                ComputedValue::TextUnderlinePosition(self.text_underline_position)
            }
            PropertyId::TextUnderlineOffset => {
                ComputedValue::LengthPercentageOrAuto(self.text_underline_offset)
            }
            PropertyId::Width => ComputedValue::LengthPercentageOrAuto(self.width),
            PropertyId::ColumnRuleWidth
                if matches!(
                    self.advanced_layout_value(PropertyId::ColumnRuleStyle),
                    ComputedValue::AdvancedLayout(AdvancedLayoutValue::ColumnRuleStyle(
                        ColumnRuleStyle::None | ColumnRuleStyle::Hidden
                    ))
                ) =>
            {
                ComputedValue::AdvancedLayout(AdvancedLayoutValue::ColumnRuleWidth(Length::Px(0.0)))
            }
            _ => self
                .visual_value(property)
                .map(ComputedValue::Visual)
                .unwrap_or_else(|| self.advanced_layout_value(property)),
        };

        ComputedStyleEntry { property, value }
    }

    fn color_entry(&self, property: PropertyId, rgba: (u8, u8, u8, u8)) -> ComputedValue {
        if self.current_color_mask & (1 << property.as_index()) != 0 {
            ComputedValue::CurrentColor
        } else {
            ComputedValue::Color(rgba)
        }
    }

    /// Returns CSS-owned computed paint inputs for a registered visual longhand.
    pub fn visual_value(&self, property: PropertyId) -> Option<ComputedVisualValue> {
        let crate::InitialStyleValue::Visual(initial) = property.initial_value() else {
            return None;
        };
        if let Some(values) = &self.visual
            && let Ok(index) = values.binary_search_by_key(&property, |(id, _)| *id)
        {
            return Some(values[index].1.clone());
        }
        Some(initial.initial_value())
    }

    fn advanced_layout_value(&self, property: PropertyId) -> ComputedValue {
        if let Some(values) = &self.advanced_layout
            && let Ok(index) = values.binary_search_by_key(&property, |(id, _)| *id)
        {
            return ComputedValue::AdvancedLayout(values[index].1.clone());
        }
        let crate::InitialStyleValue::AdvancedLayout(initial) = property.initial_value() else {
            unreachable!("every other property has a computed style field");
        };
        ComputedValue::AdvancedLayout(initial.into())
    }

    /// Iterates computed entries in canonical property order.
    pub fn entries(&self) -> impl Iterator<Item = ComputedStyleEntry> + '_ {
        property_registry().ids().map(|property| self.get(property))
    }

    /// Stable debug snapshot for computed-style regression tests.
    pub fn to_debug_snapshot(&self) -> String {
        let mut out = String::from("version: 1\ncomputed-style\n");
        for entry in self.entries() {
            let _ = writeln!(
                out,
                "  {}: {}",
                entry.property().name(),
                entry.value().to_debug_label()
            );
        }
        out
    }

    /// Stable one-line summary for rendering phase-boundary snapshots.
    ///
    /// This intentionally focuses on the computed fields that downstream
    /// layout and paint phases currently consume most directly.
    pub fn to_boundary_debug_label(&self) -> String {
        let mut out = String::new();
        let box_metrics = self.box_metrics();
        let _ = write!(
            out,
            "display={} overflow={} position={} z-index={} color={} background={} font-size={} width={} height={} margin={} padding={} border={}",
            self.display().as_css_keyword(),
            overflow_debug_label(self.overflow()),
            position_debug_label(self.position()),
            z_index_debug_label(self.z_index()),
            rgba_debug_label(self.color()),
            rgba_debug_label(self.background_color()),
            length_debug_label(self.font_size()),
            optional_length_percentage_debug_label(self.width()),
            optional_length_percentage_debug_label(self.height()),
            box_sides_debug_label(
                box_metrics.margin_top,
                box_metrics.margin_right,
                box_metrics.margin_bottom,
                box_metrics.margin_left,
            ),
            box_sides_debug_label(
                box_metrics.padding_top,
                box_metrics.padding_right,
                box_metrics.padding_bottom,
                box_metrics.padding_left,
            ),
            box_sides_debug_label(
                box_metrics.border_top,
                box_metrics.border_right,
                box_metrics.border_bottom,
                box_metrics.border_left,
            ),
        );
        out
    }
}

fn overflow_debug_label(overflow: Overflow) -> &'static str {
    match overflow {
        Overflow::Visible => "visible",
        Overflow::Hidden => "hidden",
        Overflow::Clip => "clip",
        Overflow::Scroll => "scroll",
        Overflow::Auto => "auto",
    }
}

fn position_debug_label(position: Position) -> &'static str {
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

fn rgba_debug_label((r, g, b, a): (u8, u8, u8, u8)) -> String {
    format!("rgba({r},{g},{b},{a})")
}

fn length_debug_label(length: Length) -> String {
    match length {
        Length::Px(px) => format!("{px:.2}px"),
    }
}

fn length_percentage_debug_label(value: LengthPercentage) -> String {
    match value {
        LengthPercentage::Length(length) => length_debug_label(length),
        LengthPercentage::Percentage(percentage) => format!("{:.2}%", percentage.percent()),
    }
}

fn optional_length_percentage_debug_label(value: Option<LengthPercentage>) -> String {
    match value {
        Some(value) => length_percentage_debug_label(value),
        None => "auto".to_string(),
    }
}

fn box_sides_debug_label(top: f32, right: f32, bottom: f32, left: f32) -> String {
    format!("[{top:.2},{right:.2},{bottom:.2},{left:.2}]")
}

/// One computed entry in a total `ComputedStyle`.
#[derive(Clone, Debug, PartialEq)]
pub struct ComputedStyleEntry {
    property: PropertyId,
    value: ComputedValue,
}

impl ComputedStyleEntry {
    pub fn property(&self) -> PropertyId {
        self.property
    }

    pub fn value(&self) -> ComputedValue {
        self.value.clone()
    }

    pub(super) fn into_value(self) -> ComputedValue {
        self.value
    }
}

/// Error returned when a `ComputedStyle` cannot be assembled into a total,
/// property-type-correct result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComputedStyleBuildError {
    DuplicateProperty {
        property: PropertyId,
    },
    MissingProperties {
        missing_properties: Vec<PropertyId>,
    },
    ValueKindMismatch {
        property: PropertyId,
        expected: PropertyComputedValueKind,
        actual: ComputedValueDiscriminant,
    },
}

impl std::fmt::Display for ComputedStyleBuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateProperty { property } => {
                write!(
                    f,
                    "computed style records property '{}' more than once",
                    property.name()
                )
            }
            Self::MissingProperties { missing_properties } => {
                write!(f, "computed style is missing supported properties: ")?;
                for (index, property) in missing_properties.iter().enumerate() {
                    if index > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", property.name())?;
                }
                Ok(())
            }
            Self::ValueKindMismatch {
                property,
                expected,
                actual,
            } => write!(
                f,
                "computed style property '{}' expected {}, got {}",
                property.name(),
                expected.as_debug_label(),
                actual.as_debug_label()
            ),
        }
    }
}

impl std::error::Error for ComputedStyleBuildError {}
