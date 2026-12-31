use super::{
    registry::{PropertyNameLookupEntry, PropertyRegistration},
    types::{
        InitialStyleValue, PropertyComputedValueKind, PropertyId, PropertyInvalidationImpact,
        PropertyLengthSignPolicy, PropertyMetadata, PropertySpecifiedValueKind,
    },
};

pub(super) const PROPERTY_REGISTRATION_DATA: [PropertyRegistration; 53] = [
    PropertyRegistration::new(
        PropertyId::BackgroundColor,
        "background-color",
        PropertyMetadata::not_inherited(
            InitialStyleValue::TransparentColor,
            PropertySpecifiedValueKind::Color,
            PropertyComputedValueKind::AbsoluteColor,
            PropertyInvalidationImpact::paint_only(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::BorderBottomColor,
        "border-bottom-color",
        PropertyMetadata::not_inherited(
            InitialStyleValue::TransparentColor,
            PropertySpecifiedValueKind::Color,
            PropertyComputedValueKind::AbsoluteColor,
            PropertyInvalidationImpact::paint_only(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::BorderBottomStyle,
        "border-bottom-style",
        PropertyMetadata::not_inherited(
            InitialStyleValue::BorderStyleNone,
            PropertySpecifiedValueKind::BorderStyleKeyword,
            PropertyComputedValueKind::BorderStyleKeyword,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::BorderBottomWidth,
        "border-bottom-width",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::BorderLeftColor,
        "border-left-color",
        PropertyMetadata::not_inherited(
            InitialStyleValue::TransparentColor,
            PropertySpecifiedValueKind::Color,
            PropertyComputedValueKind::AbsoluteColor,
            PropertyInvalidationImpact::paint_only(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::BorderLeftStyle,
        "border-left-style",
        PropertyMetadata::not_inherited(
            InitialStyleValue::BorderStyleNone,
            PropertySpecifiedValueKind::BorderStyleKeyword,
            PropertyComputedValueKind::BorderStyleKeyword,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::BorderLeftWidth,
        "border-left-width",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::BorderRightColor,
        "border-right-color",
        PropertyMetadata::not_inherited(
            InitialStyleValue::TransparentColor,
            PropertySpecifiedValueKind::Color,
            PropertyComputedValueKind::AbsoluteColor,
            PropertyInvalidationImpact::paint_only(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::BorderRightStyle,
        "border-right-style",
        PropertyMetadata::not_inherited(
            InitialStyleValue::BorderStyleNone,
            PropertySpecifiedValueKind::BorderStyleKeyword,
            PropertyComputedValueKind::BorderStyleKeyword,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::BorderRightWidth,
        "border-right-width",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::BorderTopColor,
        "border-top-color",
        PropertyMetadata::not_inherited(
            InitialStyleValue::TransparentColor,
            PropertySpecifiedValueKind::Color,
            PropertyComputedValueKind::AbsoluteColor,
            PropertyInvalidationImpact::paint_only(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::BorderTopStyle,
        "border-top-style",
        PropertyMetadata::not_inherited(
            InitialStyleValue::BorderStyleNone,
            PropertySpecifiedValueKind::BorderStyleKeyword,
            PropertyComputedValueKind::BorderStyleKeyword,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::BorderTopWidth,
        "border-top-width",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::Color,
        "color",
        PropertyMetadata::inherited(
            InitialStyleValue::ColorBlack,
            PropertySpecifiedValueKind::Color,
            PropertyComputedValueKind::AbsoluteColor,
            PropertyInvalidationImpact::inherited_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::Display,
        "display",
        PropertyMetadata::not_inherited(
            InitialStyleValue::DisplayInline,
            PropertySpecifiedValueKind::DisplayKeyword,
            PropertyComputedValueKind::DisplayKeyword,
            PropertyInvalidationImpact::box_tree_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::FontSize,
        "font-size",
        PropertyMetadata::inherited(
            InitialStyleValue::FontSizePx16,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyInvalidationImpact::inherited_text_metrics_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::Height,
        "height",
        PropertyMetadata::not_inherited(
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::MarginBottom,
        "margin-bottom",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyInvalidationImpact::layout_and_paint(),
        )
        .with_length_sign(PropertyLengthSignPolicy::AllowNegative),
    ),
    PropertyRegistration::new(
        PropertyId::MarginLeft,
        "margin-left",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyInvalidationImpact::layout_and_paint(),
        )
        .with_length_sign(PropertyLengthSignPolicy::AllowNegative),
    ),
    PropertyRegistration::new(
        PropertyId::MarginRight,
        "margin-right",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyInvalidationImpact::layout_and_paint(),
        )
        .with_length_sign(PropertyLengthSignPolicy::AllowNegative),
    ),
    PropertyRegistration::new(
        PropertyId::MarginTop,
        "margin-top",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyInvalidationImpact::layout_and_paint(),
        )
        .with_length_sign(PropertyLengthSignPolicy::AllowNegative),
    ),
    PropertyRegistration::new(
        PropertyId::MaxWidth,
        "max-width",
        PropertyMetadata::not_inherited(
            InitialStyleValue::NoneKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrNone,
            PropertyComputedValueKind::LengthPercentageOrNone,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::MinWidth,
        "min-width",
        PropertyMetadata::not_inherited(
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::Overflow,
        "overflow",
        PropertyMetadata::not_inherited(
            InitialStyleValue::OverflowVisible,
            PropertySpecifiedValueKind::OverflowKeyword,
            PropertyComputedValueKind::OverflowKeyword,
            PropertyInvalidationImpact::overflow_clip_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::OutlineColor,
        "outline-color",
        PropertyMetadata::not_inherited(
            InitialStyleValue::TransparentColor,
            PropertySpecifiedValueKind::Color,
            PropertyComputedValueKind::AbsoluteColor,
            PropertyInvalidationImpact::paint_only(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::OutlineStyle,
        "outline-style",
        PropertyMetadata::not_inherited(
            InitialStyleValue::OutlineStyleNone,
            PropertySpecifiedValueKind::OutlineStyleKeyword,
            PropertyComputedValueKind::OutlineStyleKeyword,
            PropertyInvalidationImpact::paint_only(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::OutlineWidth,
        "outline-width",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyInvalidationImpact::paint_only(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::PaddingBottom,
        "padding-bottom",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::PaddingLeft,
        "padding-left",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::PaddingRight,
        "padding-right",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::PaddingTop,
        "padding-top",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::Position,
        "position",
        PropertyMetadata::not_inherited(
            InitialStyleValue::PositionStatic,
            PropertySpecifiedValueKind::PositionKeyword,
            PropertyComputedValueKind::PositionKeyword,
            PropertyInvalidationImpact::positioned_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::TextDecorationLine,
        "text-decoration-line",
        PropertyMetadata::not_inherited(
            InitialStyleValue::TextDecorationLineNone,
            PropertySpecifiedValueKind::TextDecorationLineKeyword,
            PropertyComputedValueKind::TextDecorationLineKeyword,
            PropertyInvalidationImpact::paint_only(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::Width,
        "width",
        PropertyMetadata::not_inherited(
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::ZIndex,
        "z-index",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ZIndexAuto,
            PropertySpecifiedValueKind::ZIndex,
            PropertyComputedValueKind::ZIndex,
            PropertyInvalidationImpact::conservative_layout_paint_order_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::Bottom,
        "bottom",
        PropertyMetadata::not_inherited(
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyInvalidationImpact::overflow_clip_layout_paint(),
        )
        .with_length_sign(PropertyLengthSignPolicy::AllowNegative),
    ),
    PropertyRegistration::new(
        PropertyId::BreakAfter,
        "break-after",
        PropertyMetadata::not_inherited(
            InitialStyleValue::BreakBetweenAuto,
            PropertySpecifiedValueKind::BreakBetweenKeyword,
            PropertyComputedValueKind::BreakBetweenKeyword,
            PropertyInvalidationImpact::fragmentation_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::BreakBefore,
        "break-before",
        PropertyMetadata::not_inherited(
            InitialStyleValue::BreakBetweenAuto,
            PropertySpecifiedValueKind::BreakBetweenKeyword,
            PropertyComputedValueKind::BreakBetweenKeyword,
            PropertyInvalidationImpact::fragmentation_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::BreakInside,
        "break-inside",
        PropertyMetadata::not_inherited(
            InitialStyleValue::BreakInsideAuto,
            PropertySpecifiedValueKind::BreakInsideKeyword,
            PropertyComputedValueKind::BreakInsideKeyword,
            PropertyInvalidationImpact::fragmentation_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::Clear,
        "clear",
        PropertyMetadata::not_inherited(
            InitialStyleValue::ClearNone,
            PropertySpecifiedValueKind::ClearKeyword,
            PropertyComputedValueKind::ClearKeyword,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::Float,
        "float",
        PropertyMetadata::not_inherited(
            InitialStyleValue::FloatNone,
            PropertySpecifiedValueKind::FloatKeyword,
            PropertyComputedValueKind::FloatKeyword,
            PropertyInvalidationImpact::layout_paint_order_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::Left,
        "left",
        PropertyMetadata::not_inherited(
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyInvalidationImpact::overflow_clip_layout_paint(),
        )
        .with_length_sign(PropertyLengthSignPolicy::AllowNegative),
    ),
    PropertyRegistration::new(
        PropertyId::Right,
        "right",
        PropertyMetadata::not_inherited(
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyInvalidationImpact::overflow_clip_layout_paint(),
        )
        .with_length_sign(PropertyLengthSignPolicy::AllowNegative),
    ),
    PropertyRegistration::new(
        PropertyId::Top,
        "top",
        PropertyMetadata::not_inherited(
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyInvalidationImpact::overflow_clip_layout_paint(),
        )
        .with_length_sign(PropertyLengthSignPolicy::AllowNegative),
    ),
    PropertyRegistration::new(
        PropertyId::FontFamily,
        "font-family",
        PropertyMetadata::inherited(
            InitialStyleValue::FontFamilyDefault,
            PropertySpecifiedValueKind::FontFamily,
            PropertyComputedValueKind::FontFamily,
            PropertyInvalidationImpact::inherited_text_metrics_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::FontStyle,
        "font-style",
        PropertyMetadata::inherited(
            InitialStyleValue::FontStyleNormal,
            PropertySpecifiedValueKind::FontStyle,
            PropertyComputedValueKind::FontStyle,
            PropertyInvalidationImpact::inherited_text_metrics_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::FontWeight,
        "font-weight",
        PropertyMetadata::inherited(
            InitialStyleValue::FontWeightNormal,
            PropertySpecifiedValueKind::FontWeight,
            PropertyComputedValueKind::FontWeight,
            PropertyInvalidationImpact::inherited_text_metrics_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::LineHeight,
        "line-height",
        PropertyMetadata::inherited(
            InitialStyleValue::LineHeightNormal,
            PropertySpecifiedValueKind::LineHeight,
            PropertyComputedValueKind::LineHeight,
            PropertyInvalidationImpact::inherited_text_metrics_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::OverflowWrap,
        "overflow-wrap",
        PropertyMetadata::inherited(
            InitialStyleValue::OverflowWrapNormal,
            PropertySpecifiedValueKind::OverflowWrap,
            PropertyComputedValueKind::OverflowWrap,
            PropertyInvalidationImpact::inherited_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::TextAlign,
        "text-align",
        PropertyMetadata::inherited(
            InitialStyleValue::TextAlignStart,
            PropertySpecifiedValueKind::TextAlign,
            PropertyComputedValueKind::TextAlign,
            PropertyInvalidationImpact::inherited_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::TextTransform,
        "text-transform",
        PropertyMetadata::inherited(
            InitialStyleValue::TextTransformNone,
            PropertySpecifiedValueKind::TextTransform,
            PropertyComputedValueKind::TextTransform,
            PropertyInvalidationImpact::inherited_text_metrics_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::WhiteSpace,
        "white-space",
        PropertyMetadata::inherited(
            InitialStyleValue::WhiteSpaceNormal,
            PropertySpecifiedValueKind::WhiteSpace,
            PropertyComputedValueKind::WhiteSpace,
            PropertyInvalidationImpact::inherited_layout_paint(),
        ),
    ),
    PropertyRegistration::new(
        PropertyId::WordBreak,
        "word-break",
        PropertyMetadata::inherited(
            InitialStyleValue::WordBreakNormal,
            PropertySpecifiedValueKind::WordBreak,
            PropertyComputedValueKind::WordBreak,
            PropertyInvalidationImpact::inherited_layout_paint(),
        ),
    ),
];

pub(super) const PROPERTY_LOOKUP_BY_NAME: [PropertyNameLookupEntry; 53] = [
    PropertyNameLookupEntry::new("background-color", PropertyId::BackgroundColor),
    PropertyNameLookupEntry::new("border-bottom-color", PropertyId::BorderBottomColor),
    PropertyNameLookupEntry::new("border-bottom-style", PropertyId::BorderBottomStyle),
    PropertyNameLookupEntry::new("border-bottom-width", PropertyId::BorderBottomWidth),
    PropertyNameLookupEntry::new("border-left-color", PropertyId::BorderLeftColor),
    PropertyNameLookupEntry::new("border-left-style", PropertyId::BorderLeftStyle),
    PropertyNameLookupEntry::new("border-left-width", PropertyId::BorderLeftWidth),
    PropertyNameLookupEntry::new("border-right-color", PropertyId::BorderRightColor),
    PropertyNameLookupEntry::new("border-right-style", PropertyId::BorderRightStyle),
    PropertyNameLookupEntry::new("border-right-width", PropertyId::BorderRightWidth),
    PropertyNameLookupEntry::new("border-top-color", PropertyId::BorderTopColor),
    PropertyNameLookupEntry::new("border-top-style", PropertyId::BorderTopStyle),
    PropertyNameLookupEntry::new("border-top-width", PropertyId::BorderTopWidth),
    PropertyNameLookupEntry::new("bottom", PropertyId::Bottom),
    PropertyNameLookupEntry::new("break-after", PropertyId::BreakAfter),
    PropertyNameLookupEntry::new("break-before", PropertyId::BreakBefore),
    PropertyNameLookupEntry::new("break-inside", PropertyId::BreakInside),
    PropertyNameLookupEntry::new("clear", PropertyId::Clear),
    PropertyNameLookupEntry::new("color", PropertyId::Color),
    PropertyNameLookupEntry::new("display", PropertyId::Display),
    PropertyNameLookupEntry::new("float", PropertyId::Float),
    PropertyNameLookupEntry::new("font-family", PropertyId::FontFamily),
    PropertyNameLookupEntry::new("font-size", PropertyId::FontSize),
    PropertyNameLookupEntry::new("font-style", PropertyId::FontStyle),
    PropertyNameLookupEntry::new("font-weight", PropertyId::FontWeight),
    PropertyNameLookupEntry::new("height", PropertyId::Height),
    PropertyNameLookupEntry::new("left", PropertyId::Left),
    PropertyNameLookupEntry::new("line-height", PropertyId::LineHeight),
    PropertyNameLookupEntry::new("margin-bottom", PropertyId::MarginBottom),
    PropertyNameLookupEntry::new("margin-left", PropertyId::MarginLeft),
    PropertyNameLookupEntry::new("margin-right", PropertyId::MarginRight),
    PropertyNameLookupEntry::new("margin-top", PropertyId::MarginTop),
    PropertyNameLookupEntry::new("max-width", PropertyId::MaxWidth),
    PropertyNameLookupEntry::new("min-width", PropertyId::MinWidth),
    PropertyNameLookupEntry::new("outline-color", PropertyId::OutlineColor),
    PropertyNameLookupEntry::new("outline-style", PropertyId::OutlineStyle),
    PropertyNameLookupEntry::new("outline-width", PropertyId::OutlineWidth),
    PropertyNameLookupEntry::new("overflow", PropertyId::Overflow),
    PropertyNameLookupEntry::new("overflow-wrap", PropertyId::OverflowWrap),
    PropertyNameLookupEntry::new("padding-bottom", PropertyId::PaddingBottom),
    PropertyNameLookupEntry::new("padding-left", PropertyId::PaddingLeft),
    PropertyNameLookupEntry::new("padding-right", PropertyId::PaddingRight),
    PropertyNameLookupEntry::new("padding-top", PropertyId::PaddingTop),
    PropertyNameLookupEntry::new("position", PropertyId::Position),
    PropertyNameLookupEntry::new("right", PropertyId::Right),
    PropertyNameLookupEntry::new("text-align", PropertyId::TextAlign),
    PropertyNameLookupEntry::new("text-decoration-line", PropertyId::TextDecorationLine),
    PropertyNameLookupEntry::new("text-transform", PropertyId::TextTransform),
    PropertyNameLookupEntry::new("top", PropertyId::Top),
    PropertyNameLookupEntry::new("white-space", PropertyId::WhiteSpace),
    PropertyNameLookupEntry::new("width", PropertyId::Width),
    PropertyNameLookupEntry::new("word-break", PropertyId::WordBreak),
    PropertyNameLookupEntry::new("z-index", PropertyId::ZIndex),
];
