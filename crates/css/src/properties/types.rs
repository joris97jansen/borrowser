use super::registry::property_registry;
use crate::values::{AdvancedLayoutInitial, AdvancedLayoutValueKind, visual::VisualValueKind};

/// Engine-owned identifier for one supported CSS property.
///
/// Ordering is canonical and stable. Both cascade and computed-style assembly
/// rely on `ALL` remaining deterministic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum PropertyId {
    BackgroundColor,
    BorderBottomColor,
    BorderBottomStyle,
    BorderBottomWidth,
    BorderLeftColor,
    BorderLeftStyle,
    BorderLeftWidth,
    BorderRightColor,
    BorderRightStyle,
    BorderRightWidth,
    BorderTopColor,
    BorderTopStyle,
    BorderTopWidth,
    Color,
    Display,
    FontSize,
    Height,
    MarginBottom,
    MarginLeft,
    MarginRight,
    MarginTop,
    MaxWidth,
    MinWidth,
    Overflow,
    OutlineColor,
    OutlineStyle,
    OutlineWidth,
    PaddingBottom,
    PaddingLeft,
    PaddingRight,
    PaddingTop,
    Position,
    TextDecorationLine,
    Width,
    ZIndex,
    Bottom,
    BreakAfter,
    BreakBefore,
    BreakInside,
    Clear,
    Float,
    Left,
    Right,
    Top,
    FontFamily,
    FontStyle,
    FontWeight,
    LineHeight,
    OverflowWrap,
    TextAlign,
    TextTransform,
    WhiteSpace,
    WordBreak,
    FlexDirection,
    FlexWrap,
    FlexGrow,
    FlexShrink,
    FlexBasis,
    Order,
    JustifyContent,
    AlignContent,
    AlignItems,
    AlignSelf,
    RowGap,
    ColumnGap,
    GridTemplateColumns,
    GridTemplateRows,
    GridTemplateAreas,
    GridAutoColumns,
    GridAutoRows,
    GridAutoFlow,
    GridColumnStart,
    GridColumnEnd,
    GridRowStart,
    GridRowEnd,
    TableLayout,
    BorderCollapse,
    BorderSpacing,
    CaptionSide,
    EmptyCells,
    ColumnCount,
    ColumnWidth,
    ColumnFill,
    ColumnRuleWidth,
    ColumnRuleStyle,
    ColumnRuleColor,
    VerticalAlign,
    TextDecorationColor,
    TextDecorationStyle,
    TextDecorationThickness,
    TextUnderlineOffset,
    TextUnderlinePosition,
    JustifyItems,
    JustifySelf,
    BackgroundAttachment,
    BackgroundClip,
    BackgroundImage,
    BackgroundOrigin,
    BackgroundPosition,
    BackgroundRepeat,
    BackgroundSize,
    BorderBottomLeftRadius,
    BorderBottomRightRadius,
    BorderTopLeftRadius,
    BorderTopRightRadius,
    BoxShadow,
    Filter,
    Opacity,
    TextShadow,
    Transform,
    TransformOrigin,
}

impl PropertyId {
    pub const ALL: [Self; 111] = [
        Self::BackgroundColor,
        Self::BorderBottomColor,
        Self::BorderBottomStyle,
        Self::BorderBottomWidth,
        Self::BorderLeftColor,
        Self::BorderLeftStyle,
        Self::BorderLeftWidth,
        Self::BorderRightColor,
        Self::BorderRightStyle,
        Self::BorderRightWidth,
        Self::BorderTopColor,
        Self::BorderTopStyle,
        Self::BorderTopWidth,
        Self::Color,
        Self::Display,
        Self::FontSize,
        Self::Height,
        Self::MarginBottom,
        Self::MarginLeft,
        Self::MarginRight,
        Self::MarginTop,
        Self::MaxWidth,
        Self::MinWidth,
        Self::Overflow,
        Self::OutlineColor,
        Self::OutlineStyle,
        Self::OutlineWidth,
        Self::PaddingBottom,
        Self::PaddingLeft,
        Self::PaddingRight,
        Self::PaddingTop,
        Self::Position,
        Self::TextDecorationLine,
        Self::Width,
        Self::ZIndex,
        Self::Bottom,
        Self::BreakAfter,
        Self::BreakBefore,
        Self::BreakInside,
        Self::Clear,
        Self::Float,
        Self::Left,
        Self::Right,
        Self::Top,
        Self::FontFamily,
        Self::FontStyle,
        Self::FontWeight,
        Self::LineHeight,
        Self::OverflowWrap,
        Self::TextAlign,
        Self::TextTransform,
        Self::WhiteSpace,
        Self::WordBreak,
        Self::FlexDirection,
        Self::FlexWrap,
        Self::FlexGrow,
        Self::FlexShrink,
        Self::FlexBasis,
        Self::Order,
        Self::JustifyContent,
        Self::AlignContent,
        Self::AlignItems,
        Self::AlignSelf,
        Self::RowGap,
        Self::ColumnGap,
        Self::GridTemplateColumns,
        Self::GridTemplateRows,
        Self::GridTemplateAreas,
        Self::GridAutoColumns,
        Self::GridAutoRows,
        Self::GridAutoFlow,
        Self::GridColumnStart,
        Self::GridColumnEnd,
        Self::GridRowStart,
        Self::GridRowEnd,
        Self::TableLayout,
        Self::BorderCollapse,
        Self::BorderSpacing,
        Self::CaptionSide,
        Self::EmptyCells,
        Self::ColumnCount,
        Self::ColumnWidth,
        Self::ColumnFill,
        Self::ColumnRuleWidth,
        Self::ColumnRuleStyle,
        Self::ColumnRuleColor,
        Self::VerticalAlign,
        Self::TextDecorationColor,
        Self::TextDecorationStyle,
        Self::TextDecorationThickness,
        Self::TextUnderlineOffset,
        Self::TextUnderlinePosition,
        Self::JustifyItems,
        Self::JustifySelf,
        Self::BackgroundAttachment,
        Self::BackgroundClip,
        Self::BackgroundImage,
        Self::BackgroundOrigin,
        Self::BackgroundPosition,
        Self::BackgroundRepeat,
        Self::BackgroundSize,
        Self::BorderBottomLeftRadius,
        Self::BorderBottomRightRadius,
        Self::BorderTopLeftRadius,
        Self::BorderTopRightRadius,
        Self::BoxShadow,
        Self::Filter,
        Self::Opacity,
        Self::TextShadow,
        Self::Transform,
        Self::TransformOrigin,
    ];

    pub const fn as_index(self) -> usize {
        match self {
            Self::BackgroundColor => 0,
            Self::BorderBottomColor => 1,
            Self::BorderBottomStyle => 2,
            Self::BorderBottomWidth => 3,
            Self::BorderLeftColor => 4,
            Self::BorderLeftStyle => 5,
            Self::BorderLeftWidth => 6,
            Self::BorderRightColor => 7,
            Self::BorderRightStyle => 8,
            Self::BorderRightWidth => 9,
            Self::BorderTopColor => 10,
            Self::BorderTopStyle => 11,
            Self::BorderTopWidth => 12,
            Self::Color => 13,
            Self::Display => 14,
            Self::FontSize => 15,
            Self::Height => 16,
            Self::MarginBottom => 17,
            Self::MarginLeft => 18,
            Self::MarginRight => 19,
            Self::MarginTop => 20,
            Self::MaxWidth => 21,
            Self::MinWidth => 22,
            Self::Overflow => 23,
            Self::OutlineColor => 24,
            Self::OutlineStyle => 25,
            Self::OutlineWidth => 26,
            Self::PaddingBottom => 27,
            Self::PaddingLeft => 28,
            Self::PaddingRight => 29,
            Self::PaddingTop => 30,
            Self::Position => 31,
            Self::TextDecorationLine => 32,
            Self::Width => 33,
            Self::ZIndex => 34,
            Self::Bottom => 35,
            Self::BreakAfter => 36,
            Self::BreakBefore => 37,
            Self::BreakInside => 38,
            Self::Clear => 39,
            Self::Float => 40,
            Self::Left => 41,
            Self::Right => 42,
            Self::Top => 43,
            Self::FontFamily => 44,
            Self::FontStyle => 45,
            Self::FontWeight => 46,
            Self::LineHeight => 47,
            Self::OverflowWrap => 48,
            Self::TextAlign => 49,
            Self::TextTransform => 50,
            Self::WhiteSpace => 51,
            Self::WordBreak => 52,
            Self::FlexDirection => 53,
            Self::FlexWrap => 54,
            Self::FlexGrow => 55,
            Self::FlexShrink => 56,
            Self::FlexBasis => 57,
            Self::Order => 58,
            Self::JustifyContent => 59,
            Self::AlignContent => 60,
            Self::AlignItems => 61,
            Self::AlignSelf => 62,
            Self::RowGap => 63,
            Self::ColumnGap => 64,
            Self::GridTemplateColumns => 65,
            Self::GridTemplateRows => 66,
            Self::GridTemplateAreas => 67,
            Self::GridAutoColumns => 68,
            Self::GridAutoRows => 69,
            Self::GridAutoFlow => 70,
            Self::GridColumnStart => 71,
            Self::GridColumnEnd => 72,
            Self::GridRowStart => 73,
            Self::GridRowEnd => 74,
            Self::TableLayout => 75,
            Self::BorderCollapse => 76,
            Self::BorderSpacing => 77,
            Self::CaptionSide => 78,
            Self::EmptyCells => 79,
            Self::ColumnCount => 80,
            Self::ColumnWidth => 81,
            Self::ColumnFill => 82,
            Self::ColumnRuleWidth => 83,
            Self::ColumnRuleStyle => 84,
            Self::ColumnRuleColor => 85,
            Self::VerticalAlign => 86,
            Self::TextDecorationColor => 87,
            Self::TextDecorationStyle => 88,
            Self::TextDecorationThickness => 89,
            Self::TextUnderlineOffset => 90,
            Self::TextUnderlinePosition => 91,
            Self::JustifyItems => 92,
            Self::JustifySelf => 93,
            Self::BackgroundAttachment => 94,
            Self::BackgroundClip => 95,
            Self::BackgroundImage => 96,
            Self::BackgroundOrigin => 97,
            Self::BackgroundPosition => 98,
            Self::BackgroundRepeat => 99,
            Self::BackgroundSize => 100,
            Self::BorderBottomLeftRadius => 101,
            Self::BorderBottomRightRadius => 102,
            Self::BorderTopLeftRadius => 103,
            Self::BorderTopRightRadius => 104,
            Self::BoxShadow => 105,
            Self::Filter => 106,
            Self::Opacity => 107,
            Self::TextShadow => 108,
            Self::Transform => 109,
            Self::TransformOrigin => 110,
        }
    }

    pub fn name(self) -> &'static str {
        property_registry().get(self).name()
    }

    /// Maps a canonical property name from the model layer into the supported
    /// property subset.
    pub fn from_name(name: &str) -> Option<Self> {
        property_registry().lookup_id(name)
    }

    /// Returns the normative shared metadata for this property.
    ///
    /// Contributors should extend the registry rather than restating
    /// inheritance/default/value-kind facts in downstream subsystems.
    pub fn metadata(self) -> PropertyMetadata {
        property_registry().get(self).metadata()
    }

    /// Returns the cascade-owned initial/default value for this property.
    ///
    /// Cascade owns source selection for initial/default fill. The computed
    /// layer later interprets the chosen initial/default token into a typed
    /// computed value and must not invent missing-property defaults
    /// independently.
    pub fn initial_value(self) -> InitialStyleValue {
        self.metadata().initial
    }
}

/// Shared property metadata consumed by cascade and computed-style code.
///
/// `PropertyId` is the stable identity; `PropertyMetadata` is the normative
/// fact table attached to that identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PropertyMetadata {
    pub inheritance: PropertyInheritance,
    pub initial: InitialStyleValue,
    pub specified_value: PropertySpecifiedValueKind,
    pub computed_value: PropertyComputedValueKind,
    pub invalid_value_policy: PropertyInvalidValuePolicy,
    pub length_sign: PropertyLengthSignPolicy,
    pub invalidation_impact: PropertyInvalidationImpact,
}

impl PropertyMetadata {
    pub const fn inherited(
        initial: InitialStyleValue,
        specified_value: PropertySpecifiedValueKind,
        computed_value: PropertyComputedValueKind,
        invalidation_impact: PropertyInvalidationImpact,
    ) -> Self {
        Self {
            inheritance: PropertyInheritance::Inherited,
            initial,
            specified_value,
            computed_value,
            invalid_value_policy: PropertyInvalidValuePolicy::RejectDeclaration,
            length_sign: default_length_sign_policy(specified_value),
            invalidation_impact,
        }
    }

    pub const fn not_inherited(
        initial: InitialStyleValue,
        specified_value: PropertySpecifiedValueKind,
        computed_value: PropertyComputedValueKind,
        invalidation_impact: PropertyInvalidationImpact,
    ) -> Self {
        Self {
            inheritance: PropertyInheritance::NotInherited,
            initial,
            specified_value,
            computed_value,
            invalid_value_policy: PropertyInvalidValuePolicy::RejectDeclaration,
            length_sign: default_length_sign_policy(specified_value),
            invalidation_impact,
        }
    }

    pub const fn with_length_sign(mut self, length_sign: PropertyLengthSignPolicy) -> Self {
        self.length_sign = length_sign;
        self
    }
}

const fn default_length_sign_policy(
    specified_value: PropertySpecifiedValueKind,
) -> PropertyLengthSignPolicy {
    match specified_value {
        PropertySpecifiedValueKind::AdvancedLayout(_) | PropertySpecifiedValueKind::Visual(_) => {
            PropertyLengthSignPolicy::NotLength
        }
        PropertySpecifiedValueKind::TextDecorationThickness => {
            PropertyLengthSignPolicy::NonNegative
        }
        PropertySpecifiedValueKind::Color
        | PropertySpecifiedValueKind::BorderStyleKeyword
        | PropertySpecifiedValueKind::OutlineStyleKeyword
        | PropertySpecifiedValueKind::TextDecorationLineKeyword
        | PropertySpecifiedValueKind::TextDecorationColor
        | PropertySpecifiedValueKind::TextDecorationStyle
        | PropertySpecifiedValueKind::TextUnderlinePosition
        | PropertySpecifiedValueKind::DisplayKeyword
        | PropertySpecifiedValueKind::OverflowKeyword
        | PropertySpecifiedValueKind::PositionKeyword
        | PropertySpecifiedValueKind::FloatKeyword
        | PropertySpecifiedValueKind::ClearKeyword
        | PropertySpecifiedValueKind::BreakBetweenKeyword
        | PropertySpecifiedValueKind::BreakInsideKeyword
        | PropertySpecifiedValueKind::FontFamily
        | PropertySpecifiedValueKind::FontStyle
        | PropertySpecifiedValueKind::FontWeight
        | PropertySpecifiedValueKind::OverflowWrap
        | PropertySpecifiedValueKind::TextAlign
        | PropertySpecifiedValueKind::VerticalAlign
        | PropertySpecifiedValueKind::TextTransform
        | PropertySpecifiedValueKind::WhiteSpace
        | PropertySpecifiedValueKind::WordBreak
        | PropertySpecifiedValueKind::ZIndex => PropertyLengthSignPolicy::NotLength,
        PropertySpecifiedValueKind::Length
        | PropertySpecifiedValueKind::BorderWidth
        | PropertySpecifiedValueKind::LineHeight
        | PropertySpecifiedValueKind::LengthPercentageOrAuto
        | PropertySpecifiedValueKind::LengthPercentageOrNone => {
            PropertyLengthSignPolicy::NonNegative
        }
    }
}

/// Whether a property inherits when no local winning declaration exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertyInheritance {
    Inherited,
    NotInherited,
}

impl PropertyInheritance {
    pub fn as_debug_label(self) -> &'static str {
        match self {
            Self::Inherited => "inherited",
            Self::NotInherited => "not-inherited",
        }
    }
}

/// Typed specified-value shape the property parser is expected to emit.
///
/// Specified-value parsing preserves percentages. Computation resolves them
/// when CSS supplies the basis, as with line-height. Box percentages that
/// need geometry remain for Layout to resolve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertySpecifiedValueKind {
    Visual(VisualValueKind),
    BorderWidth,
    AdvancedLayout(AdvancedLayoutValueKind),
    BorderStyleKeyword,
    OutlineStyleKeyword,
    TextDecorationLineKeyword,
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
    DisplayKeyword,
    OverflowKeyword,
    PositionKeyword,
    FloatKeyword,
    ClearKeyword,
    BreakBetweenKeyword,
    BreakInsideKeyword,
    ZIndex,
    Length,
    LengthPercentageOrAuto,
    LengthPercentageOrNone,
}

impl PropertySpecifiedValueKind {
    pub fn as_debug_label(self) -> &'static str {
        match self {
            Self::Visual(kind) => kind.as_debug_label(),
            Self::BorderWidth => "line-width",
            Self::AdvancedLayout(kind) => kind.as_debug_label(),
            Self::BorderStyleKeyword => "border-style-keyword",
            Self::OutlineStyleKeyword => "outline-style-keyword",
            Self::TextDecorationLineKeyword => "text-decoration-line-keyword",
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
            Self::DisplayKeyword => "display-keyword",
            Self::OverflowKeyword => "overflow-keyword",
            Self::PositionKeyword => "position-keyword",
            Self::FloatKeyword => "float-keyword",
            Self::ClearKeyword => "clear-keyword",
            Self::BreakBetweenKeyword => "break-between-keyword",
            Self::BreakInsideKeyword => "break-inside-keyword",
            Self::ZIndex => "z-index",
            Self::Length => "length",
            Self::LengthPercentageOrAuto => "length-percentage-or-auto",
            Self::LengthPercentageOrNone => "length-percentage-or-none",
        }
    }
}

/// Typed computed-value shape exposed to runtime consumers through
/// `ComputedStyle`.
///
/// "Absolute" here means normalized to the engine's current CSS-px-only
/// contract for the supported subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertyComputedValueKind {
    Visual(VisualValueKind),
    VisualColor,
    AdvancedLayout(AdvancedLayoutValueKind),
    AbsoluteColor,
    BorderStyleKeyword,
    OutlineStyleKeyword,
    TextDecorationLineKeyword,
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
    DisplayKeyword,
    OverflowKeyword,
    PositionKeyword,
    FloatKeyword,
    ClearKeyword,
    BreakBetweenKeyword,
    BreakInsideKeyword,
    ZIndex,
    AbsoluteLength,
    LengthPercentageOrAuto,
    LengthPercentageOrNone,
}

impl PropertyComputedValueKind {
    pub fn as_debug_label(self) -> &'static str {
        match self {
            Self::Visual(kind) => kind.as_debug_label(),
            Self::VisualColor => "computed-visual-color",
            Self::AdvancedLayout(kind) => kind.as_debug_label(),
            Self::AbsoluteColor => "absolute-color",
            Self::BorderStyleKeyword => "border-style-keyword",
            Self::OutlineStyleKeyword => "outline-style-keyword",
            Self::TextDecorationLineKeyword => "text-decoration-line-keyword",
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
            Self::DisplayKeyword => "display-keyword",
            Self::OverflowKeyword => "overflow-keyword",
            Self::PositionKeyword => "position-keyword",
            Self::FloatKeyword => "float-keyword",
            Self::ClearKeyword => "clear-keyword",
            Self::BreakBetweenKeyword => "break-between-keyword",
            Self::BreakInsideKeyword => "break-inside-keyword",
            Self::ZIndex => "z-index",
            Self::AbsoluteLength => "absolute-length",
            Self::LengthPercentageOrAuto => "length-percentage-or-auto",
            Self::LengthPercentageOrNone => "length-percentage-or-none",
        }
    }
}

/// Invalid-value handling rule for the current supported subset.
///
/// Current policy is intentionally strict: if a declaration cannot be parsed
/// into the property's specified-value representation, the declaration is
/// rejected at the property pipeline layer. Layout, painting, and other
/// runtime consumers must not attempt post-hoc recovery for supported
/// properties. The cascade then falls back to another winner, inheritance, or
/// the initial/default contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertyInvalidValuePolicy {
    RejectDeclaration,
}

impl PropertyInvalidValuePolicy {
    pub fn as_debug_label(self) -> &'static str {
        match self {
            Self::RejectDeclaration => "reject-declaration",
        }
    }
}

/// Sign policy for length branches accepted by a supported property.
///
/// This lives in property metadata so specified-value parsers do not keep a
/// second property rule table for value-range behavior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertyLengthSignPolicy {
    NotLength,
    AllowNegative,
    NonNegative,
}

impl PropertyLengthSignPolicy {
    pub fn as_debug_label(self) -> &'static str {
        match self {
            Self::NotLength => "not-length",
            Self::AllowNegative => "allow-negative",
            Self::NonNegative => "non-negative",
        }
    }
}

/// CSS-owned invalidation impact flags for one supported longhand.
///
/// AD7 keeps property invalidation semantics in the CSS property registry.
/// The flags are composable positive CSS facts because one property can affect
/// multiple engine concerns at once, such as inherited style, text metrics,
/// layout, paint order, and overflow clipping. Browser/runtime consumes only a
/// derived CSS-owned runtime projection; it must not inspect these flags to
/// define CSS property meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PropertyInvalidationImpact {
    flags: u16,
    conservative: bool,
}

impl PropertyInvalidationImpact {
    const INHERITED_STYLE: u16 = 1 << 0;
    const BOX_TREE: u16 = 1 << 1;
    const LAYOUT: u16 = 1 << 2;
    const TEXT_METRICS: u16 = 1 << 3;
    const PAINT: u16 = 1 << 4;
    const PAINT_ORDER: u16 = 1 << 5;
    const OVERFLOW_CLIP: u16 = 1 << 6;
    const FUTURE_COMPOSITOR: u16 = 1 << 7;
    const FRAGMENTATION: u16 = 1 << 8;
    const INTRINSIC_SIZE: u16 = 1 << 9;
    const PAINT_CLIP: u16 = 1 << 10;
    const VISUAL_EFFECT: u16 = 1 << 11;

    const fn new(flags: u16, conservative: bool) -> Self {
        Self {
            flags,
            conservative,
        }
    }

    pub const fn paint_only() -> Self {
        Self::new(Self::PAINT, false)
    }

    pub const fn inherited_paint() -> Self {
        Self::new(Self::INHERITED_STYLE | Self::PAINT, false)
    }

    pub const fn layout_and_paint() -> Self {
        Self::new(Self::LAYOUT | Self::PAINT, false)
    }

    pub const fn box_tree_layout_paint() -> Self {
        Self::new(Self::BOX_TREE | Self::LAYOUT | Self::PAINT, false)
    }

    pub const fn inherited_layout_paint() -> Self {
        Self::new(Self::INHERITED_STYLE | Self::LAYOUT | Self::PAINT, false)
    }

    pub const fn inherited_text_metrics_layout_paint() -> Self {
        Self::new(
            Self::INHERITED_STYLE | Self::TEXT_METRICS | Self::LAYOUT | Self::PAINT,
            false,
        )
    }

    pub const fn overflow_clip_layout_paint() -> Self {
        Self::new(Self::OVERFLOW_CLIP | Self::LAYOUT | Self::PAINT, false)
    }

    pub const fn paint_order_paint() -> Self {
        Self::new(Self::PAINT | Self::PAINT_ORDER, false)
    }

    pub const fn with_paint_clip(mut self) -> Self {
        self.flags |= Self::PAINT_CLIP;
        self
    }

    pub const fn with_visual_effect(mut self) -> Self {
        self.flags |= Self::VISUAL_EFFECT;
        self
    }

    pub const fn with_future_compositor(mut self) -> Self {
        self.flags |= Self::FUTURE_COMPOSITOR;
        self
    }

    pub const fn affects_paint_clip(self) -> bool {
        self.has_flag(Self::PAINT_CLIP)
    }

    pub const fn affects_visual_effect(self) -> bool {
        self.has_flag(Self::VISUAL_EFFECT)
    }

    pub const fn layout_paint_order_paint() -> Self {
        Self::new(Self::LAYOUT | Self::PAINT_ORDER | Self::PAINT, false)
    }

    pub const fn positioned_layout_paint() -> Self {
        Self::new(
            Self::LAYOUT | Self::PAINT | Self::PAINT_ORDER | Self::OVERFLOW_CLIP,
            false,
        )
    }

    pub const fn fragmentation_layout_paint() -> Self {
        Self::new(Self::FRAGMENTATION | Self::LAYOUT | Self::PAINT, false)
    }

    pub const fn with_intrinsic_size(mut self) -> Self {
        self.flags |= Self::INTRINSIC_SIZE;
        self
    }

    pub const fn affects_intrinsic_size(self) -> bool {
        self.has_flag(Self::INTRINSIC_SIZE)
    }

    pub const fn conservative_layout_paint_order_paint() -> Self {
        Self::new(Self::LAYOUT | Self::PAINT_ORDER | Self::PAINT, true)
    }

    pub const fn future_compositor_metadata() -> Self {
        Self::new(Self::FUTURE_COMPOSITOR, false)
    }

    pub const fn is_conservative(self) -> bool {
        self.conservative
    }

    pub const fn affects_inherited_style(self) -> bool {
        self.has_flag(Self::INHERITED_STYLE)
    }

    pub const fn affects_box_tree(self) -> bool {
        self.has_flag(Self::BOX_TREE)
    }

    pub const fn affects_layout(self) -> bool {
        self.has_flag(Self::LAYOUT)
    }

    pub const fn affects_text_metrics(self) -> bool {
        self.has_flag(Self::TEXT_METRICS)
    }

    pub const fn affects_paint(self) -> bool {
        self.has_flag(Self::PAINT)
    }

    pub const fn affects_paint_order(self) -> bool {
        self.has_flag(Self::PAINT_ORDER)
    }

    pub const fn affects_overflow_clip(self) -> bool {
        self.has_flag(Self::OVERFLOW_CLIP)
    }

    pub const fn affects_fragmentation(self) -> bool {
        self.has_flag(Self::FRAGMENTATION)
    }

    pub const fn affects_future_compositor(self) -> bool {
        self.has_flag(Self::FUTURE_COMPOSITOR)
    }

    pub const fn requires_runtime_layout(self) -> bool {
        self.affects_box_tree()
            || self.affects_layout()
            || self.affects_text_metrics()
            || self.affects_overflow_clip()
            || self.affects_fragmentation()
            || self.affects_intrinsic_size()
    }

    pub const fn requires_runtime_paint(self) -> bool {
        self.affects_paint()
            || self.affects_paint_order()
            || self.affects_overflow_clip()
            || self.affects_paint_clip()
            || self.affects_visual_effect()
    }

    pub fn to_debug_label(self) -> String {
        let mut labels = Vec::new();
        if self.affects_inherited_style() {
            labels.push("inherited-style");
        }
        if self.affects_box_tree() {
            labels.push("box-tree");
        }
        if self.affects_layout() {
            labels.push("layout");
        }
        if self.affects_intrinsic_size() {
            labels.push("intrinsic-size");
        }
        if self.affects_text_metrics() {
            labels.push("text-metrics");
        }
        if self.affects_paint() {
            labels.push("paint");
        }
        if self.affects_paint_order() {
            labels.push("paint-order");
        }
        if self.affects_overflow_clip() {
            labels.push("overflow-clip");
        }
        if self.affects_fragmentation() {
            labels.push("fragmentation");
        }
        if self.affects_paint_clip() {
            labels.push("paint-clip");
        }
        if self.affects_visual_effect() {
            labels.push("visual-effect");
        }
        if self.affects_future_compositor() {
            labels.push("future-compositor");
        }

        let mut label = labels.join("+");
        if self.conservative {
            if !label.is_empty() {
                label.push('+');
            }
            label.push_str("conservative");
        }
        label
    }

    const fn has_flag(self, flag: u16) -> bool {
        self.flags & flag != 0
    }
}

/// Cascade-owned initial/default values for the current property subset.
///
/// These are not typed computed values. The computed-value layer remains
/// responsible for converting these tokens into normalized runtime data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitialStyleValue {
    Visual(VisualValueKind),
    BorderWidthMedium,
    AdvancedLayout(AdvancedLayoutInitial),
    BorderStyleNone,
    OutlineStyleNone,
    ColorBlack,
    TransparentColor,
    DisplayInline,
    FontSizePx16,
    FontFamilyDefault,
    FontStyleNormal,
    FontWeightNormal,
    LineHeightNormal,
    OverflowWrapNormal,
    TextAlignStart,
    VerticalAlignBaseline,
    TextTransformNone,
    WhiteSpaceNormal,
    WordBreakNormal,
    ZeroPx,
    AutoKeyword,
    NoneKeyword,
    OverflowVisible,
    PositionStatic,
    TextDecorationLineNone,
    CurrentColor,
    TextDecorationStyleSolid,
    TextDecorationThicknessAuto,
    TextUnderlinePositionAuto,
    ZIndexAuto,
    FloatNone,
    ClearNone,
    BreakBetweenAuto,
    BreakInsideAuto,
}

impl InitialStyleValue {
    pub fn as_debug_label(self) -> &'static str {
        match self {
            Self::Visual(kind) => kind.initial_text(),
            Self::BorderWidthMedium => "medium",
            Self::AdvancedLayout(value) => value.keyword(),
            Self::BorderStyleNone => "none",
            Self::OutlineStyleNone => "none",
            Self::ColorBlack => "black",
            Self::TransparentColor => "transparent",
            Self::DisplayInline => "inline",
            Self::FontSizePx16 => "16px",
            Self::FontFamilyDefault => "sans-serif",
            Self::FontStyleNormal => "normal",
            Self::FontWeightNormal => "normal",
            Self::LineHeightNormal => "normal",
            Self::OverflowWrapNormal => "normal",
            Self::TextAlignStart => "start",
            Self::VerticalAlignBaseline => "baseline",
            Self::TextTransformNone => "none",
            Self::WhiteSpaceNormal => "normal",
            Self::WordBreakNormal => "normal",
            Self::ZeroPx => "0px",
            Self::AutoKeyword => "auto",
            Self::NoneKeyword => "none",
            Self::OverflowVisible => "visible",
            Self::PositionStatic => "static",
            Self::TextDecorationLineNone => "none",
            Self::CurrentColor => "currentcolor",
            Self::TextDecorationStyleSolid => "solid",
            Self::TextDecorationThicknessAuto => "auto",
            Self::TextUnderlinePositionAuto => "auto",
            Self::ZIndexAuto => "auto",
            Self::FloatNone => "none",
            Self::ClearNone => "none",
            Self::BreakBetweenAuto => "auto",
            Self::BreakInsideAuto => "auto",
        }
    }
}
