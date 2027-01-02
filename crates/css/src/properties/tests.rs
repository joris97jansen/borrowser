use super::{
    InitialStyleValue, PropertyComputedValueKind, PropertyId, PropertyInheritance,
    PropertyInvalidValuePolicy, PropertyInvalidationImpact, PropertyLengthSignPolicy,
    PropertySpecifiedValueKind, ShorthandId, SpecifiedToComputedConversionRule,
    data::PROPERTY_LOOKUP_BY_NAME, property_registry, property_value_boundaries,
    property_value_boundary_debug_snapshot, shorthand_registry,
};
use std::collections::BTreeSet;

fn assert_explicit_invalidation_impact(property: PropertyId) {
    let impact = property.metadata().invalidation_impact;
    assert!(
        impact.affects_inherited_style()
            || impact.affects_box_tree()
            || impact.affects_layout()
            || impact.affects_text_metrics()
            || impact.affects_paint()
            || impact.affects_paint_order()
            || impact.affects_overflow_clip()
            || impact.affects_future_compositor(),
        "{} must expose explicit invalidation impact metadata",
        property.name()
    );
    assert!(
        !impact.to_debug_label().is_empty(),
        "{} must expose a deterministic invalidation impact debug label",
        property.name()
    );
}

#[test]
fn property_registry_entries_are_total_canonical_and_metadata_backed() {
    let expected = [
        (
            PropertyId::BackgroundColor,
            PropertyInheritance::NotInherited,
            InitialStyleValue::TransparentColor,
            PropertySpecifiedValueKind::Color,
            PropertyComputedValueKind::VisualColor,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::paint_only(),
        ),
        (
            PropertyId::BorderBottomColor,
            PropertyInheritance::NotInherited,
            InitialStyleValue::CurrentColor,
            PropertySpecifiedValueKind::Color,
            PropertyComputedValueKind::VisualColor,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::paint_only(),
        ),
        (
            PropertyId::BorderBottomStyle,
            PropertyInheritance::NotInherited,
            InitialStyleValue::BorderStyleNone,
            PropertySpecifiedValueKind::BorderStyleKeyword,
            PropertyComputedValueKind::BorderStyleKeyword,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::BorderBottomWidth,
            PropertyInheritance::NotInherited,
            InitialStyleValue::BorderWidthMedium,
            PropertySpecifiedValueKind::BorderWidth,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::BorderLeftColor,
            PropertyInheritance::NotInherited,
            InitialStyleValue::CurrentColor,
            PropertySpecifiedValueKind::Color,
            PropertyComputedValueKind::VisualColor,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::paint_only(),
        ),
        (
            PropertyId::BorderLeftStyle,
            PropertyInheritance::NotInherited,
            InitialStyleValue::BorderStyleNone,
            PropertySpecifiedValueKind::BorderStyleKeyword,
            PropertyComputedValueKind::BorderStyleKeyword,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::BorderLeftWidth,
            PropertyInheritance::NotInherited,
            InitialStyleValue::BorderWidthMedium,
            PropertySpecifiedValueKind::BorderWidth,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::BorderRightColor,
            PropertyInheritance::NotInherited,
            InitialStyleValue::CurrentColor,
            PropertySpecifiedValueKind::Color,
            PropertyComputedValueKind::VisualColor,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::paint_only(),
        ),
        (
            PropertyId::BorderRightStyle,
            PropertyInheritance::NotInherited,
            InitialStyleValue::BorderStyleNone,
            PropertySpecifiedValueKind::BorderStyleKeyword,
            PropertyComputedValueKind::BorderStyleKeyword,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::BorderRightWidth,
            PropertyInheritance::NotInherited,
            InitialStyleValue::BorderWidthMedium,
            PropertySpecifiedValueKind::BorderWidth,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::BorderTopColor,
            PropertyInheritance::NotInherited,
            InitialStyleValue::CurrentColor,
            PropertySpecifiedValueKind::Color,
            PropertyComputedValueKind::VisualColor,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::paint_only(),
        ),
        (
            PropertyId::BorderTopStyle,
            PropertyInheritance::NotInherited,
            InitialStyleValue::BorderStyleNone,
            PropertySpecifiedValueKind::BorderStyleKeyword,
            PropertyComputedValueKind::BorderStyleKeyword,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::BorderTopWidth,
            PropertyInheritance::NotInherited,
            InitialStyleValue::BorderWidthMedium,
            PropertySpecifiedValueKind::BorderWidth,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::Color,
            PropertyInheritance::Inherited,
            InitialStyleValue::ColorBlack,
            PropertySpecifiedValueKind::Color,
            PropertyComputedValueKind::AbsoluteColor,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::inherited_paint(),
        ),
        (
            PropertyId::Display,
            PropertyInheritance::NotInherited,
            InitialStyleValue::DisplayInline,
            PropertySpecifiedValueKind::DisplayKeyword,
            PropertyComputedValueKind::DisplayKeyword,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::box_tree_layout_paint().with_intrinsic_size(),
        ),
        (
            PropertyId::FontSize,
            PropertyInheritance::Inherited,
            InitialStyleValue::FontSizePx16,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::inherited_text_metrics_layout_paint(),
        ),
        (
            PropertyId::Height,
            PropertyInheritance::NotInherited,
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::MarginBottom,
            PropertyInheritance::NotInherited,
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyLengthSignPolicy::AllowNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::MarginLeft,
            PropertyInheritance::NotInherited,
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyLengthSignPolicy::AllowNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::MarginRight,
            PropertyInheritance::NotInherited,
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyLengthSignPolicy::AllowNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::MarginTop,
            PropertyInheritance::NotInherited,
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyLengthSignPolicy::AllowNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::MaxWidth,
            PropertyInheritance::NotInherited,
            InitialStyleValue::NoneKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrNone,
            PropertyComputedValueKind::LengthPercentageOrNone,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::MinWidth,
            PropertyInheritance::NotInherited,
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::Overflow,
            PropertyInheritance::NotInherited,
            InitialStyleValue::OverflowVisible,
            PropertySpecifiedValueKind::OverflowKeyword,
            PropertyComputedValueKind::OverflowKeyword,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::overflow_clip_layout_paint(),
        ),
        (
            PropertyId::OutlineColor,
            PropertyInheritance::NotInherited,
            InitialStyleValue::TransparentColor,
            PropertySpecifiedValueKind::Color,
            PropertyComputedValueKind::VisualColor,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::paint_only(),
        ),
        (
            PropertyId::OutlineStyle,
            PropertyInheritance::NotInherited,
            InitialStyleValue::OutlineStyleNone,
            PropertySpecifiedValueKind::OutlineStyleKeyword,
            PropertyComputedValueKind::OutlineStyleKeyword,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::paint_only(),
        ),
        (
            PropertyId::OutlineWidth,
            PropertyInheritance::NotInherited,
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::paint_only(),
        ),
        (
            PropertyId::PaddingBottom,
            PropertyInheritance::NotInherited,
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::PaddingLeft,
            PropertyInheritance::NotInherited,
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::PaddingRight,
            PropertyInheritance::NotInherited,
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::PaddingTop,
            PropertyInheritance::NotInherited,
            InitialStyleValue::ZeroPx,
            PropertySpecifiedValueKind::Length,
            PropertyComputedValueKind::AbsoluteLength,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::Position,
            PropertyInheritance::NotInherited,
            InitialStyleValue::PositionStatic,
            PropertySpecifiedValueKind::PositionKeyword,
            PropertyComputedValueKind::PositionKeyword,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::positioned_layout_paint(),
        ),
        (
            PropertyId::TextDecorationLine,
            PropertyInheritance::NotInherited,
            InitialStyleValue::TextDecorationLineNone,
            PropertySpecifiedValueKind::TextDecorationLineKeyword,
            PropertyComputedValueKind::TextDecorationLineKeyword,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::paint_only(),
        ),
        (
            PropertyId::Width,
            PropertyInheritance::NotInherited,
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::ZIndex,
            PropertyInheritance::NotInherited,
            InitialStyleValue::ZIndexAuto,
            PropertySpecifiedValueKind::ZIndex,
            PropertyComputedValueKind::ZIndex,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::conservative_layout_paint_order_paint(),
        ),
        (
            PropertyId::Bottom,
            PropertyInheritance::NotInherited,
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyLengthSignPolicy::AllowNegative,
            PropertyInvalidationImpact::overflow_clip_layout_paint(),
        ),
        (
            PropertyId::BreakAfter,
            PropertyInheritance::NotInherited,
            InitialStyleValue::BreakBetweenAuto,
            PropertySpecifiedValueKind::BreakBetweenKeyword,
            PropertyComputedValueKind::BreakBetweenKeyword,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::fragmentation_layout_paint(),
        ),
        (
            PropertyId::BreakBefore,
            PropertyInheritance::NotInherited,
            InitialStyleValue::BreakBetweenAuto,
            PropertySpecifiedValueKind::BreakBetweenKeyword,
            PropertyComputedValueKind::BreakBetweenKeyword,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::fragmentation_layout_paint(),
        ),
        (
            PropertyId::BreakInside,
            PropertyInheritance::NotInherited,
            InitialStyleValue::BreakInsideAuto,
            PropertySpecifiedValueKind::BreakInsideKeyword,
            PropertyComputedValueKind::BreakInsideKeyword,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::fragmentation_layout_paint(),
        ),
        (
            PropertyId::Clear,
            PropertyInheritance::NotInherited,
            InitialStyleValue::ClearNone,
            PropertySpecifiedValueKind::ClearKeyword,
            PropertyComputedValueKind::ClearKeyword,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::Float,
            PropertyInheritance::NotInherited,
            InitialStyleValue::FloatNone,
            PropertySpecifiedValueKind::FloatKeyword,
            PropertyComputedValueKind::FloatKeyword,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::layout_paint_order_paint(),
        ),
        (
            PropertyId::Left,
            PropertyInheritance::NotInherited,
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyLengthSignPolicy::AllowNegative,
            PropertyInvalidationImpact::overflow_clip_layout_paint(),
        ),
        (
            PropertyId::Right,
            PropertyInheritance::NotInherited,
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyLengthSignPolicy::AllowNegative,
            PropertyInvalidationImpact::overflow_clip_layout_paint(),
        ),
        (
            PropertyId::Top,
            PropertyInheritance::NotInherited,
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyLengthSignPolicy::AllowNegative,
            PropertyInvalidationImpact::overflow_clip_layout_paint(),
        ),
        (
            PropertyId::FontFamily,
            PropertyInheritance::Inherited,
            InitialStyleValue::FontFamilyDefault,
            PropertySpecifiedValueKind::FontFamily,
            PropertyComputedValueKind::FontFamily,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::inherited_text_metrics_layout_paint(),
        ),
        (
            PropertyId::FontStyle,
            PropertyInheritance::Inherited,
            InitialStyleValue::FontStyleNormal,
            PropertySpecifiedValueKind::FontStyle,
            PropertyComputedValueKind::FontStyle,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::inherited_text_metrics_layout_paint(),
        ),
        (
            PropertyId::FontWeight,
            PropertyInheritance::Inherited,
            InitialStyleValue::FontWeightNormal,
            PropertySpecifiedValueKind::FontWeight,
            PropertyComputedValueKind::FontWeight,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::inherited_text_metrics_layout_paint(),
        ),
        (
            PropertyId::LineHeight,
            PropertyInheritance::Inherited,
            InitialStyleValue::LineHeightNormal,
            PropertySpecifiedValueKind::LineHeight,
            PropertyComputedValueKind::LineHeight,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::inherited_text_metrics_layout_paint(),
        ),
        (
            PropertyId::OverflowWrap,
            PropertyInheritance::Inherited,
            InitialStyleValue::OverflowWrapNormal,
            PropertySpecifiedValueKind::OverflowWrap,
            PropertyComputedValueKind::OverflowWrap,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::inherited_layout_paint(),
        ),
        (
            PropertyId::TextAlign,
            PropertyInheritance::Inherited,
            InitialStyleValue::TextAlignStart,
            PropertySpecifiedValueKind::TextAlign,
            PropertyComputedValueKind::TextAlign,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::inherited_layout_paint(),
        ),
        (
            PropertyId::TextTransform,
            PropertyInheritance::Inherited,
            InitialStyleValue::TextTransformNone,
            PropertySpecifiedValueKind::TextTransform,
            PropertyComputedValueKind::TextTransform,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::inherited_text_metrics_layout_paint(),
        ),
        (
            PropertyId::WhiteSpace,
            PropertyInheritance::Inherited,
            InitialStyleValue::WhiteSpaceNormal,
            PropertySpecifiedValueKind::WhiteSpace,
            PropertyComputedValueKind::WhiteSpace,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::inherited_layout_paint(),
        ),
        (
            PropertyId::WordBreak,
            PropertyInheritance::Inherited,
            InitialStyleValue::WordBreakNormal,
            PropertySpecifiedValueKind::WordBreak,
            PropertyComputedValueKind::WordBreak,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::inherited_layout_paint(),
        ),
        (
            PropertyId::VerticalAlign,
            PropertyInheritance::NotInherited,
            InitialStyleValue::VerticalAlignBaseline,
            PropertySpecifiedValueKind::VerticalAlign,
            PropertyComputedValueKind::VerticalAlign,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::layout_and_paint(),
        ),
        (
            PropertyId::TextDecorationColor,
            PropertyInheritance::NotInherited,
            InitialStyleValue::CurrentColor,
            PropertySpecifiedValueKind::TextDecorationColor,
            PropertyComputedValueKind::TextDecorationColor,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::paint_only(),
        ),
        (
            PropertyId::TextDecorationStyle,
            PropertyInheritance::NotInherited,
            InitialStyleValue::TextDecorationStyleSolid,
            PropertySpecifiedValueKind::TextDecorationStyle,
            PropertyComputedValueKind::TextDecorationStyle,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::paint_only(),
        ),
        (
            PropertyId::TextDecorationThickness,
            PropertyInheritance::NotInherited,
            InitialStyleValue::TextDecorationThicknessAuto,
            PropertySpecifiedValueKind::TextDecorationThickness,
            PropertyComputedValueKind::TextDecorationThickness,
            PropertyLengthSignPolicy::NonNegative,
            PropertyInvalidationImpact::paint_only(),
        ),
        (
            PropertyId::TextUnderlineOffset,
            PropertyInheritance::Inherited,
            InitialStyleValue::AutoKeyword,
            PropertySpecifiedValueKind::LengthPercentageOrAuto,
            PropertyComputedValueKind::LengthPercentageOrAuto,
            PropertyLengthSignPolicy::AllowNegative,
            PropertyInvalidationImpact::inherited_paint(),
        ),
        (
            PropertyId::TextUnderlinePosition,
            PropertyInheritance::Inherited,
            InitialStyleValue::TextUnderlinePositionAuto,
            PropertySpecifiedValueKind::TextUnderlinePosition,
            PropertyComputedValueKind::TextUnderlinePosition,
            PropertyLengthSignPolicy::NotLength,
            PropertyInvalidationImpact::inherited_paint(),
        ),
    ];

    let registry = property_registry();
    let simple = registry
        .entries()
        .iter()
        .filter(|entry| {
            !matches!(
                entry.metadata().specified_value,
                PropertySpecifiedValueKind::AdvancedLayout(_)
                    | PropertySpecifiedValueKind::Visual(_)
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(simple.len(), expected.len());

    for (
        index,
        (
            property,
            inheritance,
            initial,
            specified_value,
            computed_value,
            length_sign,
            invalidation_impact,
        ),
    ) in expected.into_iter().enumerate()
    {
        let registration = simple[index];
        assert_eq!(registration.id(), property);
        assert_eq!(registration.name(), property.name());
        assert_eq!(PropertyId::from_name(property.name()), Some(property));
        assert_eq!(registry.lookup_id(property.name()), Some(property));

        let metadata = registration.metadata();
        assert_eq!(metadata.inheritance, inheritance, "{}", property.name());
        assert_eq!(metadata.initial, initial, "{}", property.name());
        assert_eq!(
            metadata.specified_value,
            specified_value,
            "{}",
            property.name()
        );
        assert_eq!(
            metadata.computed_value,
            computed_value,
            "{}",
            property.name()
        );
        assert_eq!(
            metadata.invalid_value_policy,
            PropertyInvalidValuePolicy::RejectDeclaration,
            "{}",
            property.name()
        );
        assert_eq!(metadata.length_sign, length_sign, "{}", property.name());
        assert_eq!(
            metadata.invalidation_impact,
            invalidation_impact,
            "{}",
            property.name()
        );
        assert_eq!(property.initial_value(), initial, "{}", property.name());
    }
}

#[test]
fn supported_longhand_source_of_truth_is_registry_lookup_and_metadata_backed() {
    let registry = property_registry();
    let supported_ids = PropertyId::ALL.into_iter().collect::<BTreeSet<_>>();

    assert_eq!(registry.entries().len(), supported_ids.len());
    assert_eq!(PROPERTY_LOOKUP_BY_NAME.len(), supported_ids.len());

    let mut entry_ids = BTreeSet::new();
    let mut entry_names = BTreeSet::new();
    for (index, property) in PropertyId::ALL.into_iter().enumerate() {
        let registration = &registry.entries()[index];

        assert_eq!(registration.id(), property, "registry order drifted");
        assert_eq!(registration.name(), property.name(), "{}", property.name());
        assert!(entry_ids.insert(registration.id()), "duplicate property id");
        assert!(
            entry_names.insert(registration.name()),
            "duplicate property name {}",
            registration.name()
        );
        assert_eq!(
            registry.lookup_id(registration.name()),
            Some(property),
            "{} lookup must route through the registry",
            registration.name()
        );
        assert_eq!(
            PropertyId::from_name(registration.name()),
            Some(property),
            "{} must resolve through PropertyId::from_name",
            registration.name()
        );
        assert_eq!(
            registration.metadata(),
            property.metadata(),
            "{} must use registry-backed metadata",
            property.name()
        );
        assert_explicit_invalidation_impact(property);
    }

    assert_eq!(entry_ids, supported_ids);
    assert_eq!(entry_names.len(), supported_ids.len());

    for lookup in PROPERTY_LOOKUP_BY_NAME {
        assert!(
            supported_ids.contains(&lookup.id),
            "{} lookup must point to a supported longhand",
            lookup.name
        );
        assert_eq!(
            registry.get(lookup.id).name(),
            lookup.name,
            "{} lookup must agree with the registry registration",
            lookup.name
        );
    }
}

#[test]
fn property_registry_lookup_is_deterministic_for_representative_property_names() {
    let registry = property_registry();

    assert_eq!(
        registry.lookup("background-color").map(|entry| entry.id()),
        Some(PropertyId::BackgroundColor)
    );
    assert_eq!(
        registry.lookup("font-size").map(|entry| entry.id()),
        Some(PropertyId::FontSize)
    );
    assert_eq!(
        registry.lookup("padding-left").map(|entry| entry.id()),
        Some(PropertyId::PaddingLeft)
    );
    assert_eq!(
        registry.lookup("overflow").map(|entry| entry.id()),
        Some(PropertyId::Overflow)
    );
    assert_eq!(
        registry.lookup("outline-style").map(|entry| entry.id()),
        Some(PropertyId::OutlineStyle)
    );
    assert_eq!(
        registry
            .lookup("text-decoration-line")
            .map(|entry| entry.id()),
        Some(PropertyId::TextDecorationLine)
    );
    assert_eq!(
        registry.lookup("width").map(|entry| entry.id()),
        Some(PropertyId::Width)
    );
    assert_eq!(
        registry.lookup("z-index").map(|entry| entry.id()),
        Some(PropertyId::ZIndex)
    );
    assert_eq!(registry.lookup("zoom"), None);
    assert_eq!(registry.lookup("COLOR"), None);
}

#[test]
fn property_registry_invalidation_impact_is_explicit_for_every_supported_longhand() {
    let paint_only = [
        PropertyId::BackgroundColor,
        PropertyId::BorderBottomColor,
        PropertyId::BorderLeftColor,
        PropertyId::BorderRightColor,
        PropertyId::BorderTopColor,
        PropertyId::OutlineColor,
        PropertyId::OutlineStyle,
        PropertyId::OutlineWidth,
        PropertyId::TextDecorationLine,
        PropertyId::TextDecorationColor,
        PropertyId::TextDecorationStyle,
        PropertyId::TextDecorationThickness,
    ];
    let layout_and_paint = [
        PropertyId::BorderBottomStyle,
        PropertyId::BorderBottomWidth,
        PropertyId::BorderLeftStyle,
        PropertyId::BorderLeftWidth,
        PropertyId::BorderRightStyle,
        PropertyId::BorderRightWidth,
        PropertyId::BorderTopStyle,
        PropertyId::BorderTopWidth,
        PropertyId::Height,
        PropertyId::MarginBottom,
        PropertyId::MarginLeft,
        PropertyId::MarginRight,
        PropertyId::MarginTop,
        PropertyId::MaxWidth,
        PropertyId::MinWidth,
        PropertyId::PaddingBottom,
        PropertyId::PaddingLeft,
        PropertyId::PaddingRight,
        PropertyId::PaddingTop,
        PropertyId::Width,
        PropertyId::Clear,
        PropertyId::VerticalAlign,
    ];
    let overflow_clip = [
        PropertyId::Overflow,
        PropertyId::Top,
        PropertyId::Right,
        PropertyId::Bottom,
        PropertyId::Left,
    ];
    let fragmentation = [
        PropertyId::BreakBefore,
        PropertyId::BreakAfter,
        PropertyId::BreakInside,
    ];

    let inherited_metrics = [
        PropertyId::FontFamily,
        PropertyId::FontSize,
        PropertyId::FontStyle,
        PropertyId::FontWeight,
        PropertyId::LineHeight,
        PropertyId::TextTransform,
    ];
    let inherited_layout = [
        PropertyId::OverflowWrap,
        PropertyId::TextAlign,
        PropertyId::WhiteSpace,
        PropertyId::WordBreak,
    ];

    let inherited_paint = [
        PropertyId::Color,
        PropertyId::TextUnderlineOffset,
        PropertyId::TextUnderlinePosition,
    ];

    assert_eq!(
        paint_only.len()
            + layout_and_paint.len()
            + overflow_clip.len()
            + fragmentation.len()
            + inherited_metrics.len()
            + inherited_layout.len()
            + inherited_paint.len()
            + 4,
        property_registry()
            .entries()
            .iter()
            .filter(|entry| !matches!(
                entry.metadata().specified_value,
                PropertySpecifiedValueKind::AdvancedLayout(_)
                    | PropertySpecifiedValueKind::Visual(_)
            ))
            .count()
    );

    for property in paint_only {
        assert_explicit_invalidation_impact(property);
        assert_eq!(
            property.metadata().invalidation_impact,
            PropertyInvalidationImpact::paint_only(),
            "{}",
            property.name()
        );
    }

    for property in inherited_paint {
        assert_eq!(
            property.metadata().invalidation_impact,
            PropertyInvalidationImpact::inherited_paint()
        );
    }
    assert_eq!(
        PropertyId::Display.metadata().invalidation_impact,
        PropertyInvalidationImpact::box_tree_layout_paint().with_intrinsic_size()
    );
    for (properties, expected) in [
        (
            inherited_metrics.as_slice(),
            PropertyInvalidationImpact::inherited_text_metrics_layout_paint(),
        ),
        (
            inherited_layout.as_slice(),
            PropertyInvalidationImpact::inherited_layout_paint(),
        ),
    ] {
        for &property in properties {
            assert_explicit_invalidation_impact(property);
            assert_eq!(
                property.metadata().invalidation_impact,
                expected,
                "{}",
                property.name()
            );
        }
    }
    for property in overflow_clip {
        let impact = property.metadata().invalidation_impact;
        assert_eq!(
            impact,
            PropertyInvalidationImpact::overflow_clip_layout_paint()
        );
        assert!(impact.affects_overflow_clip());
    }
    for property in fragmentation {
        let impact = property.metadata().invalidation_impact;
        assert_eq!(
            impact,
            PropertyInvalidationImpact::fragmentation_layout_paint()
        );
        assert!(impact.affects_fragmentation());
        assert!(impact.requires_runtime_layout());
    }
    assert!(
        PropertyId::Float
            .metadata()
            .invalidation_impact
            .affects_paint_order()
    );
    assert_eq!(
        PropertyId::Position.metadata().invalidation_impact,
        PropertyInvalidationImpact::positioned_layout_paint()
    );
    assert_eq!(
        PropertyId::ZIndex.metadata().invalidation_impact,
        PropertyInvalidationImpact::conservative_layout_paint_order_paint()
    );

    assert_explicit_invalidation_impact(PropertyId::Color);
    assert_explicit_invalidation_impact(PropertyId::Display);
    assert_explicit_invalidation_impact(PropertyId::FontSize);
    assert_explicit_invalidation_impact(PropertyId::Overflow);
    assert_explicit_invalidation_impact(PropertyId::Position);
    assert_explicit_invalidation_impact(PropertyId::ZIndex);

    for property in layout_and_paint {
        assert_explicit_invalidation_impact(property);
        assert_eq!(
            property.metadata().invalidation_impact,
            PropertyInvalidationImpact::layout_and_paint(),
            "{}",
            property.name()
        );
    }
}

#[test]
fn future_compositor_impact_is_metadata_only_for_current_runtime() {
    let impact = PropertyInvalidationImpact::future_compositor_metadata();

    assert!(impact.affects_future_compositor());
    assert!(!impact.requires_runtime_layout());
    assert!(!impact.requires_runtime_paint());
    assert_eq!(impact.to_debug_label(), "future-compositor");
}

#[test]
fn property_value_boundaries_are_total_canonical_and_registry_derived() {
    let boundaries = property_value_boundaries().collect::<Vec<_>>();
    assert_eq!(boundaries.len(), PropertyId::ALL.len());
    assert_eq!(boundaries.len(), property_registry().entries().len());

    for (index, boundary) in boundaries.iter().enumerate() {
        let property = PropertyId::ALL[index];
        let metadata = property.metadata();

        assert_eq!(boundary.property, property);
        assert_eq!(boundary.name, property.name());
        assert_eq!(boundary.specified_value, metadata.specified_value);
        assert_eq!(boundary.computed_value, metadata.computed_value);
        assert_eq!(boundary.inheritance, metadata.inheritance);
        assert_eq!(boundary.initial, metadata.initial);
    }
}

#[test]
fn property_value_boundaries_classify_representative_conversion_rules() {
    let boundaries = property_value_boundaries().collect::<Vec<_>>();
    let conversion_for = |property| {
        boundaries
            .iter()
            .find(|boundary| boundary.property == property)
            .unwrap_or_else(|| panic!("missing boundary for {}", property.name()))
            .conversion
    };

    assert_eq!(
        conversion_for(PropertyId::Color),
        SpecifiedToComputedConversionRule::ColorToRgba
    );
    assert_eq!(
        conversion_for(PropertyId::Display),
        SpecifiedToComputedConversionRule::KeywordToComputedEnum
    );
    assert_eq!(
        conversion_for(PropertyId::FontSize),
        SpecifiedToComputedConversionRule::LengthToCssPx
    );
    assert_eq!(
        conversion_for(PropertyId::Width),
        SpecifiedToComputedConversionRule::LengthPercentageOrAutoPreservingPercentages
    );
    assert_eq!(
        conversion_for(PropertyId::MaxWidth),
        SpecifiedToComputedConversionRule::LengthPercentageOrNonePreservingPercentages
    );
    assert_eq!(
        conversion_for(PropertyId::ZIndex),
        SpecifiedToComputedConversionRule::ZIndexAutoOrInteger
    );
}

#[test]
fn property_value_boundary_snapshot_is_deterministic() {
    assert_eq!(
        property_value_boundary_debug_snapshot(),
        include_str!("../../tests/fixtures/properties/value_boundaries.snap")
    );
}

#[test]
fn property_registry_classifies_representative_ad7_impact_flags() {
    for property in [
        PropertyId::BackgroundColor,
        PropertyId::OutlineWidth,
        PropertyId::TextDecorationLine,
    ] {
        let impact = property.metadata().invalidation_impact;
        assert!(impact.affects_paint(), "{}", property.name());
        assert!(!impact.requires_runtime_layout(), "{}", property.name());
        assert!(!impact.is_conservative(), "{}", property.name());
    }

    let color = PropertyId::Color.metadata().invalidation_impact;
    assert!(color.affects_inherited_style());
    assert!(color.affects_paint());
    assert!(!color.requires_runtime_layout());

    let display = PropertyId::Display.metadata().invalidation_impact;
    assert!(display.affects_box_tree());
    assert!(display.requires_runtime_layout());
    assert!(display.requires_runtime_paint());

    let font_size = PropertyId::FontSize.metadata().invalidation_impact;
    assert!(font_size.affects_inherited_style());
    assert!(font_size.affects_text_metrics());
    assert!(font_size.requires_runtime_layout());

    let overflow = PropertyId::Overflow.metadata().invalidation_impact;
    assert!(overflow.affects_overflow_clip());
    assert!(overflow.requires_runtime_layout());
    assert!(overflow.requires_runtime_paint());

    let z_index = PropertyId::ZIndex.metadata().invalidation_impact;
    assert!(z_index.affects_paint_order());
    assert!(z_index.requires_runtime_layout());
    assert!(z_index.requires_runtime_paint());
    assert!(z_index.is_conservative());

    for property in [
        PropertyId::Width,
        PropertyId::PaddingLeft,
        PropertyId::BorderTopWidth,
    ] {
        let impact = property.metadata().invalidation_impact;
        assert!(impact.affects_layout(), "{}", property.name());
        assert!(impact.affects_paint(), "{}", property.name());
        assert!(!impact.affects_box_tree(), "{}", property.name());
    }
}

#[test]
fn unsupported_shorthands_are_not_registered_for_cascade_or_computed_style() {
    let registry = property_registry();
    let unsupported_shorthand_properties = [
        "background",
        "border",
        "border-color",
        "border-style",
        "border-width",
        "font",
        "margin",
        "padding",
        "text-decoration",
    ];

    for name in unsupported_shorthand_properties {
        assert_eq!(PropertyId::from_name(name), None, "{name}");
        assert_eq!(registry.lookup(name), None, "{name}");
        assert!(
            PropertyId::ALL
                .iter()
                .all(|property| property.name() != name),
            "{name}"
        );
    }
}

#[test]
fn shorthand_registry_keeps_outline_separate_from_supported_longhands() {
    let registry = shorthand_registry();
    let outline = registry
        .lookup("outline")
        .expect("outline shorthand registration");

    assert_eq!(outline.id(), ShorthandId::Outline);
    assert_eq!(outline.name(), "outline");
    assert_eq!(
        outline.longhands(),
        &[
            PropertyId::OutlineColor,
            PropertyId::OutlineStyle,
            PropertyId::OutlineWidth,
        ]
    );
    assert_eq!(
        ShorthandId::from_name("outline"),
        Some(ShorthandId::Outline)
    );
    assert_eq!(PropertyId::from_name("outline"), None);
    assert_eq!(property_registry().lookup("outline"), None);
    assert_eq!(registry.lookup_id("border"), Some(ShorthandId::Border));
}

#[test]
fn supported_shorthand_outputs_are_registered_impact_backed_longhands() {
    let longhand_universe = PropertyId::ALL.into_iter().collect::<BTreeSet<_>>();

    for shorthand in shorthand_registry().entries() {
        assert_eq!(
            PropertyId::from_name(shorthand.name()),
            None,
            "{} must remain a shorthand, not a supported longhand",
            shorthand.name()
        );
        assert_eq!(
            property_registry().lookup(shorthand.name()),
            None,
            "{} must not enter the longhand registry",
            shorthand.name()
        );
        assert!(
            !shorthand.longhands().is_empty(),
            "{} shorthand must expand into registered longhands",
            shorthand.name()
        );

        let mut expansion_ids = BTreeSet::new();
        for &property in shorthand.longhands() {
            assert!(
                longhand_universe.contains(&property),
                "{} shorthand emitted unsupported longhand {}",
                shorthand.name(),
                property.name()
            );
            assert_eq!(
                property_registry().lookup_id(property.name()),
                Some(property),
                "{} shorthand emitted a longhand missing registry lookup",
                shorthand.name()
            );
            assert!(
                expansion_ids.insert(property),
                "{} shorthand emitted duplicate longhand {}",
                shorthand.name(),
                property.name()
            );
            assert_explicit_invalidation_impact(property);
        }
    }
}

#[test]
fn text_decoration_shorthand_remains_unsupported() {
    assert_eq!(PropertyId::from_name("text-decoration"), None);
    assert_eq!(ShorthandId::from_name("text-decoration"), None);
}

#[test]
fn property_lookup_table_is_sorted_for_binary_search() {
    let names = PROPERTY_LOOKUP_BY_NAME
        .iter()
        .map(|entry| entry.name)
        .collect::<Vec<_>>();

    let mut sorted = names.clone();
    sorted.sort_unstable();

    assert_eq!(names, sorted);
}

#[test]
fn property_registry_get_returns_registration_for_every_supported_id() {
    let registry = property_registry();

    for property in PropertyId::ALL {
        let registration = registry.get(property);
        assert_eq!(registration.id(), property);
        assert_eq!(registration.name(), property.name());
        assert_eq!(registration.metadata(), property.metadata());
    }
}
