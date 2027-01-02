use super::support::*;
use super::*;

#[test]
fn computed_value_normalizes_specified_colors_to_rgba() {
    assert_eq!(
        normalized_value(PropertyId::Color, "color: RED"),
        ComputedValue::Color((255, 0, 0, 255))
    );
    assert_eq!(
        normalized_value(PropertyId::BackgroundColor, "background-color: transparent"),
        ComputedValue::Color((0, 0, 0, 0))
    );
    assert_eq!(
        normalized_value(PropertyId::Color, "color: #0fA"),
        ComputedValue::Color((0, 255, 170, 255))
    );
    assert_eq!(
        normalized_value(PropertyId::Color, "color: #1122cc"),
        ComputedValue::Color((17, 34, 204, 255))
    );
}

#[test]
fn computed_value_normalizes_display_keywords_to_runtime_enum() {
    assert_eq!(
        normalized_value(PropertyId::Display, "display: inline-block"),
        ComputedValue::Display(Display::InlineBlock)
    );
    assert_eq!(
        normalized_value(PropertyId::Display, "display: none"),
        ComputedValue::Display(Display::None)
    );
    assert_eq!(
        normalized_value(PropertyId::Display, "display: flex"),
        ComputedValue::Display(Display::Flex)
    );
}

#[test]
fn computed_value_normalizes_overflow_keywords_to_runtime_enum() {
    assert_eq!(
        normalized_value(PropertyId::Overflow, "overflow: hidden"),
        ComputedValue::Overflow(Overflow::Hidden)
    );
    assert_eq!(
        normalized_value(PropertyId::Overflow, "overflow: clip"),
        ComputedValue::Overflow(Overflow::Clip)
    );
}

#[test]
fn computed_value_normalizes_outline_keywords_to_runtime_enum() {
    assert_eq!(
        normalized_value(PropertyId::OutlineStyle, "outline-style: solid"),
        ComputedValue::OutlineStyle(OutlineStyle::Solid)
    );
    assert_eq!(
        normalized_value(PropertyId::OutlineStyle, "outline-style: none"),
        ComputedValue::OutlineStyle(OutlineStyle::None)
    );
}

#[test]
fn computed_value_normalizes_text_decoration_line_keywords_to_runtime_enum() {
    assert_eq!(
        normalized_value(
            PropertyId::TextDecorationLine,
            "text-decoration-line: underline"
        ),
        ComputedValue::TextDecorationLine(TextDecorationLines::UNDERLINE)
    );
    assert_eq!(
        normalized_value(PropertyId::TextDecorationLine, "text-decoration-line: none"),
        ComputedValue::TextDecorationLine(TextDecorationLines::NONE)
    );
}

#[test]
fn computed_value_normalizes_position_keywords_to_runtime_enum() {
    assert_eq!(
        normalized_value(PropertyId::Position, "position: relative"),
        ComputedValue::Position(Position::Relative)
    );
    assert_eq!(
        normalized_value(PropertyId::Position, "position: absolute"),
        ComputedValue::Position(Position::Absolute)
    );
}

#[test]
fn computed_value_normalizes_z_index_to_runtime_enum() {
    assert_eq!(
        normalized_value(PropertyId::ZIndex, "z-index: auto"),
        ComputedValue::ZIndex(ZIndex::Auto)
    );
    assert_eq!(
        normalized_value(PropertyId::ZIndex, "z-index: -4"),
        ComputedValue::ZIndex(ZIndex::Integer(-4))
    );
}

#[test]
fn computed_value_normalizes_lengths_to_css_px() {
    assert_eq!(
        normalized_value(PropertyId::FontSize, "font-size: 16px"),
        ComputedValue::Length(Length::Px(16.0))
    );
    assert_eq!(
        normalized_value(PropertyId::MarginLeft, "margin-left: -4.5px"),
        ComputedValue::Length(Length::Px(-4.5))
    );
    assert_eq!(
        normalized_value(PropertyId::Width, "width: 0"),
        ComputedValue::LengthPercentageOrAuto(Some(LengthPercentage::Length(Length::Px(0.0))))
    );
    assert_eq!(
        normalized_value(PropertyId::MarginTop, "margin-top: -0px"),
        ComputedValue::Length(Length::Px(0.0))
    );
}

#[test]
fn computed_value_preserves_auto_and_none_branches() {
    assert_eq!(
        normalized_value(PropertyId::Width, "width: auto"),
        ComputedValue::LengthPercentageOrAuto(None)
    );
    assert_eq!(
        normalized_value(PropertyId::Height, "height: 25px"),
        ComputedValue::LengthPercentageOrAuto(Some(LengthPercentage::Length(Length::Px(25.0))))
    );
    assert_eq!(
        normalized_value(PropertyId::MaxWidth, "max-width: none"),
        ComputedValue::LengthPercentageOrNone(None)
    );
    assert_eq!(
        normalized_value(PropertyId::MaxWidth, "max-width: 40px"),
        ComputedValue::LengthPercentageOrNone(Some(LengthPercentage::Length(Length::Px(40.0))))
    );
}

#[test]
fn computed_value_preserves_length_percentages_for_layout_resolution() {
    assert_eq!(
        normalized_value(PropertyId::Width, "width: 50%"),
        ComputedValue::LengthPercentageOrAuto(Some(LengthPercentage::Percentage(
            Percentage::from_percent(50.0).expect("finite percentage"),
        )))
    );
    assert_eq!(
        normalized_value(PropertyId::MaxWidth, "max-width: 25%"),
        ComputedValue::LengthPercentageOrNone(Some(LengthPercentage::Percentage(
            Percentage::from_percent(25.0).expect("finite percentage"),
        )))
    );
}

#[test]
fn computed_value_normalization_preserves_ad5_representative_boundaries() {
    let cases = [
        (
            PropertyId::Color,
            "color: #0f0",
            PropertyComputedValueKind::AbsoluteColor,
            SpecifiedToComputedConversionRule::ColorToRgba,
            ComputedValue::Color((0, 255, 0, 255)),
        ),
        (
            PropertyId::BackgroundColor,
            "background-color: red",
            PropertyComputedValueKind::VisualColor,
            SpecifiedToComputedConversionRule::VisualColor,
            ComputedValue::Color((255, 0, 0, 255)),
        ),
        (
            PropertyId::Display,
            "display: block",
            PropertyComputedValueKind::DisplayKeyword,
            SpecifiedToComputedConversionRule::KeywordToComputedEnum,
            ComputedValue::Display(Display::Block),
        ),
        (
            PropertyId::Overflow,
            "overflow: hidden",
            PropertyComputedValueKind::OverflowKeyword,
            SpecifiedToComputedConversionRule::KeywordToComputedEnum,
            ComputedValue::Overflow(Overflow::Hidden),
        ),
        (
            PropertyId::Width,
            "width: 50%",
            PropertyComputedValueKind::LengthPercentageOrAuto,
            SpecifiedToComputedConversionRule::LengthPercentageOrAutoPreservingPercentages,
            ComputedValue::LengthPercentageOrAuto(Some(LengthPercentage::Percentage(
                Percentage::from_percent(50.0).expect("finite percentage"),
            ))),
        ),
        (
            PropertyId::MaxWidth,
            "max-width: 25%",
            PropertyComputedValueKind::LengthPercentageOrNone,
            SpecifiedToComputedConversionRule::LengthPercentageOrNonePreservingPercentages,
            ComputedValue::LengthPercentageOrNone(Some(LengthPercentage::Percentage(
                Percentage::from_percent(25.0).expect("finite percentage"),
            ))),
        ),
        (
            PropertyId::FontSize,
            "font-size: 20px",
            PropertyComputedValueKind::AbsoluteLength,
            SpecifiedToComputedConversionRule::LengthToCssPx,
            ComputedValue::Length(Length::Px(20.0)),
        ),
        (
            PropertyId::TextDecorationLine,
            "text-decoration-line: underline",
            PropertyComputedValueKind::TextDecorationLineKeyword,
            SpecifiedToComputedConversionRule::KeywordToComputedEnum,
            ComputedValue::TextDecorationLine(TextDecorationLines::UNDERLINE),
        ),
        (
            PropertyId::ZIndex,
            "z-index: -4",
            PropertyComputedValueKind::ZIndex,
            SpecifiedToComputedConversionRule::ZIndexAutoOrInteger,
            ComputedValue::ZIndex(ZIndex::Integer(-4)),
        ),
    ];

    for (property, declaration, computed_kind, conversion, expected) in cases {
        let specified = specified_value(property, declaration);
        let boundary = property_value_boundary(property);
        assert_eq!(
            specified.kind(),
            property.metadata().specified_value,
            "{}",
            property.name()
        );
        assert_eq!(
            boundary.computed_value,
            computed_kind,
            "{}",
            property.name()
        );
        assert_eq!(boundary.conversion, conversion, "{}", property.name());

        let computed = normalize_specified_value(&specified)
            .unwrap_or_else(|error| panic!("failed to normalize {declaration}: {error}"));
        assert_eq!(computed, expected, "{}", property.name());
    }
}

#[test]
fn computed_value_normalization_matches_property_metadata_for_supported_subset() {
    let representative = [
        (PropertyId::BackgroundColor, "background-color: transparent"),
        (PropertyId::BorderBottomColor, "border-bottom-color: red"),
        (PropertyId::BorderBottomStyle, "border-bottom-style: solid"),
        (PropertyId::BorderBottomWidth, "border-bottom-width: 1px"),
        (PropertyId::BorderLeftColor, "border-left-color: green"),
        (PropertyId::BorderLeftStyle, "border-left-style: none"),
        (PropertyId::BorderLeftWidth, "border-left-width: 2px"),
        (PropertyId::BorderRightColor, "border-right-color: blue"),
        (PropertyId::BorderRightStyle, "border-right-style: solid"),
        (PropertyId::BorderRightWidth, "border-right-width: 3px"),
        (PropertyId::BorderTopColor, "border-top-color: black"),
        (PropertyId::BorderTopStyle, "border-top-style: solid"),
        (PropertyId::BorderTopWidth, "border-top-width: 4px"),
        (PropertyId::Color, "color: black"),
        (PropertyId::Display, "display: block"),
        (PropertyId::FontSize, "font-size: 16px"),
        (PropertyId::Height, "height: auto"),
        (PropertyId::MarginBottom, "margin-bottom: 1px"),
        (PropertyId::MarginLeft, "margin-left: 1px"),
        (PropertyId::MarginRight, "margin-right: 1px"),
        (PropertyId::MarginTop, "margin-top: 1px"),
        (PropertyId::MaxWidth, "max-width: none"),
        (PropertyId::MinWidth, "min-width: auto"),
        (PropertyId::Overflow, "overflow: visible"),
        (PropertyId::OutlineColor, "outline-color: red"),
        (PropertyId::OutlineStyle, "outline-style: solid"),
        (PropertyId::OutlineWidth, "outline-width: 2px"),
        (PropertyId::PaddingBottom, "padding-bottom: 1px"),
        (PropertyId::PaddingLeft, "padding-left: 1px"),
        (PropertyId::PaddingRight, "padding-right: 1px"),
        (PropertyId::PaddingTop, "padding-top: 1px"),
        (PropertyId::Position, "position: static"),
        (
            PropertyId::TextDecorationLine,
            "text-decoration-line: underline",
        ),
        (PropertyId::Width, "width: auto"),
        (PropertyId::ZIndex, "z-index: auto"),
        (PropertyId::Bottom, "bottom: -2px"),
        (PropertyId::BreakAfter, "break-after: column"),
        (PropertyId::BreakBefore, "break-before: verso"),
        (PropertyId::BreakInside, "break-inside: avoid-page"),
        (PropertyId::Clear, "clear: both"),
        (PropertyId::Float, "float: left"),
        (PropertyId::Left, "left: -25%"),
        (PropertyId::Right, "right: auto"),
        (PropertyId::Top, "top: 0"),
        (
            PropertyId::FontFamily,
            "font-family: Sample Font, monospace",
        ),
        (PropertyId::FontStyle, "font-style: italic"),
        (PropertyId::FontWeight, "font-weight: 612.5"),
        (PropertyId::LineHeight, "line-height: 1.5"),
        (PropertyId::OverflowWrap, "overflow-wrap: anywhere"),
        (PropertyId::TextAlign, "text-align: center"),
        (PropertyId::TextTransform, "text-transform: uppercase"),
        (PropertyId::WhiteSpace, "white-space: pre-wrap"),
        (PropertyId::WordBreak, "word-break: keep-all"),
        (PropertyId::FlexDirection, "flex-direction: column-reverse"),
        (PropertyId::FlexWrap, "flex-wrap: wrap-reverse"),
        (PropertyId::FlexGrow, "flex-grow: 2.5"),
        (PropertyId::FlexShrink, "flex-shrink: 0"),
        (PropertyId::FlexBasis, "flex-basis: 30%"),
        (PropertyId::Order, "order: -2"),
        (PropertyId::JustifyContent, "justify-content: space-evenly"),
        (PropertyId::AlignContent, "align-content: last baseline"),
        (PropertyId::AlignItems, "align-items: safe center"),
        (PropertyId::AlignSelf, "align-self: stretch"),
        (PropertyId::JustifyItems, "justify-items: safe right"),
        (PropertyId::JustifySelf, "justify-self: auto"),
        (PropertyId::RowGap, "row-gap: normal"),
        (PropertyId::ColumnGap, "column-gap: 12%"),
        (
            PropertyId::GridTemplateColumns,
            "grid-template-columns: repeat(2, minmax(30px, 1fr) 12%)",
        ),
        (
            PropertyId::GridTemplateRows,
            "grid-template-rows: auto max-content",
        ),
        (
            PropertyId::GridTemplateAreas,
            "grid-template-areas: \"head head\" \"nav body\"",
        ),
        (
            PropertyId::GridAutoColumns,
            "grid-auto-columns: min-content 1fr",
        ),
        (
            PropertyId::GridAutoRows,
            "grid-auto-rows: fit-content(100px)",
        ),
        (PropertyId::GridAutoFlow, "grid-auto-flow: dense column"),
        (PropertyId::GridColumnStart, "grid-column-start: Main"),
        (PropertyId::GridColumnEnd, "grid-column-end: span 2"),
        (PropertyId::GridRowStart, "grid-row-start: -1"),
        (PropertyId::GridRowEnd, "grid-row-end: 2 Side"),
        (PropertyId::TableLayout, "table-layout: fixed"),
        (PropertyId::BorderCollapse, "border-collapse: collapse"),
        (PropertyId::BorderSpacing, "border-spacing: 8px 4px"),
        (PropertyId::CaptionSide, "caption-side: bottom"),
        (PropertyId::EmptyCells, "empty-cells: hide"),
        (PropertyId::ColumnCount, "column-count: 3"),
        (PropertyId::ColumnWidth, "column-width: 240px"),
        (PropertyId::ColumnFill, "column-fill: auto"),
        (PropertyId::ColumnRuleWidth, "column-rule-width: thick"),
        (PropertyId::ColumnRuleStyle, "column-rule-style: dashed"),
        (
            PropertyId::ColumnRuleColor,
            "column-rule-color: currentcolor",
        ),
        (PropertyId::VerticalAlign, "vertical-align: top"),
        (
            PropertyId::TextDecorationColor,
            "text-decoration-color: #123",
        ),
        (
            PropertyId::TextDecorationStyle,
            "text-decoration-style: double",
        ),
        (
            PropertyId::TextDecorationThickness,
            "text-decoration-thickness: 2px",
        ),
        (
            PropertyId::TextUnderlineOffset,
            "text-underline-offset: -10%",
        ),
        (
            PropertyId::TextUnderlinePosition,
            "text-underline-position: from-font",
        ),
    ];

    // AP2 visual value kinds are exercised by the registry-complete AD9 golden.
    for property in property_registry().ids().filter(|property| {
        !matches!(
            property.metadata().computed_value,
            PropertyComputedValueKind::Visual(_)
        )
    }) {
        let (_, declaration) = representative
            .iter()
            .copied()
            .find(|(candidate, _)| *candidate == property)
            .unwrap_or_else(|| panic!("missing representative for {}", property.name()));
        assert_eq!(
            normalized_value(property, declaration).discriminant(),
            computed_value_discriminant(property.metadata().computed_value),
            "{}",
            property.name()
        );
    }
}

#[test]
fn computed_value_normalization_reports_length_out_of_runtime_range() {
    let error = normalize_specified_value(&specified_value(PropertyId::Width, "width: 1e39px"))
        .expect_err("length too large for current runtime scalar must be rejected");

    assert_eq!(error.property(), PropertyId::Width);
    assert_eq!(
        error.kind(),
        ComputedValueNormalizationErrorKind::LengthOutOfRange
    );
}

#[test]
fn computed_value_normalization_reports_metadata_value_kind_mismatch() {
    let color_value = specified_value(PropertyId::Color, "color: red")
        .value()
        .clone();
    let mismatched = SpecifiedPropertyValue::from_parts_for_test(PropertyId::Display, color_value);

    let error = normalize_specified_value(&mismatched)
        .expect_err("metadata/value mismatch must be rejected");

    assert_eq!(error.property(), PropertyId::Display);
    assert_eq!(
        error.kind(),
        ComputedValueNormalizationErrorKind::ValueKindMismatch {
            expected: PropertyComputedValueKind::DisplayKeyword,
            actual: ComputedValueDiscriminant::Color,
        }
    );
}

#[test]
fn viewport_length_requires_a_basis_even_for_zero() {
    for (property, declaration) in [
        (PropertyId::Width, "width:0vw"),
        (PropertyId::MaxWidth, "max-width:1vmin"),
        (PropertyId::FontSize, "font-size:2vh"),
    ] {
        let value = specified_value(property, declaration);
        assert_eq!(
            normalize_specified_value(&value).unwrap_err().kind(),
            ComputedValueNormalizationErrorKind::ViewportBasisUnavailable
        );
    }
}
