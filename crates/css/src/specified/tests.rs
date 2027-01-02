use super::{
    SpecifiedBorderStyleKeyword, SpecifiedColorKeyword, SpecifiedColorSyntax,
    SpecifiedDisplayKeyword, SpecifiedLengthPercentageOrAuto, SpecifiedLengthUnit,
    SpecifiedOutlineStyleKeyword, SpecifiedOverflowKeyword, SpecifiedPositionKeyword,
    SpecifiedValue, SpecifiedValueLimits, SpecifiedValueParseErrorKind, SpecifiedZIndexValue,
    expand_shorthand_declaration, parse_specified_declaration_value, parse_specified_value,
    parse_specified_value_with_limits,
};
use crate::{
    CssLengthPercentageValue, CssWideKeyword, ParseOptions, PropertyId, PropertySpecifiedValueKind,
    Rule, ShorthandExpansionErrorKind, ShorthandId, parse_stylesheet_with_options,
    property_registry,
};

fn declaration_value(css_declaration: &str) -> crate::DeclarationValue {
    let parse = parse_stylesheet_with_options(
        &format!("div {{ {css_declaration}; }}"),
        &ParseOptions::stylesheet(),
    );
    let Rule::Style(rule) = &parse.stylesheet.rules[0] else {
        panic!("expected style rule");
    };

    rule.declarations.declarations[0].value.clone()
}

fn parse(property: PropertyId, css_declaration: &str) -> super::SpecifiedPropertyValue {
    parse_specified_value(property, &declaration_value(css_declaration))
        .unwrap_or_else(|error| panic!("failed to parse {css_declaration:?}: {error}"))
}

fn parse_declaration(
    property: PropertyId,
    css_declaration: &str,
) -> super::SpecifiedDeclarationValue {
    parse_specified_declaration_value(property, &declaration_value(css_declaration))
        .unwrap_or_else(|error| panic!("failed to parse {css_declaration:?}: {error}"))
}

fn parse_error(property: PropertyId, css_declaration: &str) -> SpecifiedValueParseErrorKind {
    parse_specified_value(property, &declaration_value(css_declaration))
        .expect_err("specified value must be rejected")
        .kind()
}

fn parse_declaration_error(
    property: PropertyId,
    css_declaration: &str,
) -> SpecifiedValueParseErrorKind {
    parse_specified_declaration_value(property, &declaration_value(css_declaration))
        .expect_err("specified declaration value must be rejected")
        .kind()
}

fn expanded_value_css_text(longhand: &super::ExpandedLonghandDeclaration) -> String {
    parse_specified_declaration_value(longhand.property(), longhand.value())
        .unwrap_or_else(|error| panic!("expanded longhand failed to parse: {error}"))
        .to_css_text()
}

#[test]
fn parses_representative_property_aware_specified_values() {
    let color = parse(PropertyId::Color, "color: RED");
    assert_eq!(color.property(), PropertyId::Color);
    assert_eq!(color.kind(), PropertySpecifiedValueKind::Color);
    assert_eq!(color.to_css_text(), "red");
    let SpecifiedValue::Color(color) = color.value() else {
        panic!("expected color");
    };
    assert_eq!(
        color.syntax(),
        &SpecifiedColorSyntax::Keyword(SpecifiedColorKeyword::Red)
    );

    let background = parse(PropertyId::BackgroundColor, "background-color: #Aa00FF");
    assert_eq!(background.to_css_text(), "#aa00ff");
    let SpecifiedValue::Color(background) = background.value() else {
        panic!("expected background color");
    };
    let SpecifiedColorSyntax::Hex(hex) = background.syntax() else {
        panic!("expected hex color");
    };
    assert_eq!(hex.digits(), "aa00ff");
    assert_eq!(hex.rgba(), (170, 0, 255, 255));

    let border_style = parse(PropertyId::BorderTopStyle, "border-top-style: SOLID");
    let SpecifiedValue::BorderStyle(border_style) = border_style.value() else {
        panic!("expected border style");
    };
    assert_eq!(border_style.keyword(), SpecifiedBorderStyleKeyword::Solid);
    assert_eq!(border_style.to_css_text(), "solid");

    let outline_style = parse(PropertyId::OutlineStyle, "outline-style: SOLID");
    let SpecifiedValue::OutlineStyle(outline_style) = outline_style.value() else {
        panic!("expected outline style");
    };
    assert_eq!(outline_style.keyword(), SpecifiedOutlineStyleKeyword::Solid);
    assert_eq!(outline_style.to_css_text(), "solid");

    let display = parse(PropertyId::Display, "display: inline-block");
    let SpecifiedValue::Display(display) = display.value() else {
        panic!("expected display");
    };
    assert_eq!(display.keyword(), SpecifiedDisplayKeyword::InlineBlock);
    assert_eq!(display.to_css_text(), "inline-block");

    let display_flex = parse(PropertyId::Display, "display: FLEX");
    let SpecifiedValue::Display(display_flex) = display_flex.value() else {
        panic!("expected display");
    };
    assert_eq!(display_flex.keyword(), SpecifiedDisplayKeyword::Flex);
    assert_eq!(display_flex.to_css_text(), "flex");

    let margin = parse(PropertyId::MarginLeft, "margin-left: -4.5px");
    let SpecifiedValue::Length(length) = margin.value() else {
        panic!("expected length");
    };
    assert_eq!(length.number(), "-4.5");
    assert_eq!(length.numeric_value(), -4.5);
    assert_eq!(length.unit(), SpecifiedLengthUnit::Px);
    assert_eq!(margin.to_css_text(), "-4.5px");

    let width = parse(PropertyId::Width, "width: auto");
    assert_eq!(width.to_css_text(), "auto");

    let max_width = parse(PropertyId::MaxWidth, "max-width: none");
    assert_eq!(max_width.to_css_text(), "none");

    let overflow = parse(PropertyId::Overflow, "overflow: HIDDEN");
    let SpecifiedValue::Overflow(overflow) = overflow.value() else {
        panic!("expected overflow");
    };
    assert_eq!(overflow.keyword(), SpecifiedOverflowKeyword::Hidden);
    assert_eq!(overflow.to_css_text(), "hidden");

    let position = parse(PropertyId::Position, "position: ReLaTiVe");
    let SpecifiedValue::Position(position) = position.value() else {
        panic!("expected position");
    };
    assert_eq!(position.keyword(), SpecifiedPositionKeyword::Relative);
    assert_eq!(position.to_css_text(), "relative");

    let z_index = parse(PropertyId::ZIndex, "z-index: -3");
    let SpecifiedValue::ZIndex(z_index) = z_index.value() else {
        panic!("expected z-index");
    };
    let SpecifiedZIndexValue::Integer(integer) = z_index.value() else {
        panic!("expected integer z-index");
    };
    assert_eq!(integer.value(), -3);
    assert_eq!(z_index.to_css_text(), "-3");

    let z_index_auto = parse(PropertyId::ZIndex, "z-index: AUTO");
    assert_eq!(z_index_auto.to_css_text(), "auto");

    let text_decoration_line = parse(
        PropertyId::TextDecorationLine,
        "text-decoration-line: UNDERLINE",
    );
    let SpecifiedValue::TextDecorationLine { lines, .. } = text_decoration_line.value() else {
        panic!("expected text-decoration-line");
    };
    assert_eq!(*lines, crate::TextDecorationLines::UNDERLINE);
    assert_eq!(text_decoration_line.to_css_text(), "underline");
}

#[test]
fn parses_supported_css_wide_keywords_through_shared_declaration_parser() {
    for (property, declaration, expected) in [
        (PropertyId::Color, "color: initial", CssWideKeyword::Initial),
        (
            PropertyId::Display,
            "display: INHERIT",
            CssWideKeyword::Inherit,
        ),
        (PropertyId::Width, "width: unset", CssWideKeyword::Unset),
    ] {
        let parsed = parse_declaration(property, declaration);
        let keyword = parsed
            .css_wide_keyword()
            .unwrap_or_else(|| panic!("expected CSS-wide keyword for {declaration}"));

        assert_eq!(parsed.property(), property);
        assert_eq!(keyword.keyword(), expected);
        assert_eq!(parsed.to_css_text(), expected.as_css_keyword());
        assert!(parsed.property_value().is_none());
    }
}

#[test]
fn rejects_unsupported_css_wide_keywords_with_dedicated_error() {
    assert_eq!(
        parse_declaration_error(PropertyId::Color, "color: revert"),
        SpecifiedValueParseErrorKind::UnsupportedCssWideKeyword
    );
    assert_eq!(
        parse_declaration_error(PropertyId::Display, "display: revert-layer"),
        SpecifiedValueParseErrorKind::UnsupportedCssWideKeyword
    );
}

#[test]
fn expands_outline_shorthand_into_deterministic_longhand_order() {
    let value = declaration_value("outline: 2px solid red");
    let expansion = expand_shorthand_declaration(ShorthandId::Outline, &value)
        .expect("outline shorthand expansion");
    let longhands = expansion.longhands();

    assert_eq!(expansion.shorthand(), ShorthandId::Outline);
    assert_eq!(longhands.len(), 3);
    assert_eq!(longhands[0].property(), PropertyId::OutlineColor);
    assert_eq!(longhands[0].expansion_order(), 0);
    assert_eq!(longhands[1].property(), PropertyId::OutlineStyle);
    assert_eq!(longhands[1].expansion_order(), 1);
    assert_eq!(longhands[2].property(), PropertyId::OutlineWidth);
    assert_eq!(longhands[2].expansion_order(), 2);

    assert_eq!(expanded_value_css_text(&longhands[0]), "red");
    assert_eq!(expanded_value_css_text(&longhands[1]), "solid");
    assert_eq!(expanded_value_css_text(&longhands[2]), "2px");
}

#[test]
fn expands_outline_shorthand_components_in_mixed_authored_order() {
    let value = declaration_value("outline: #0Fa 3px solid");
    let expansion = expand_shorthand_declaration(ShorthandId::Outline, &value)
        .expect("outline shorthand expansion");
    let longhands = expansion.longhands();

    assert_eq!(expanded_value_css_text(&longhands[0]), "#0fa");
    assert_eq!(expanded_value_css_text(&longhands[1]), "solid");
    assert_eq!(expanded_value_css_text(&longhands[2]), "3px");
}

#[test]
fn expands_omitted_outline_shorthand_components_as_internal_initial_resets() {
    let value = declaration_value("outline: solid");
    let expansion = expand_shorthand_declaration(ShorthandId::Outline, &value)
        .expect("outline shorthand expansion");
    let longhands = expansion.longhands();

    assert_eq!(expanded_value_css_text(&longhands[0]), "initial");
    assert_eq!(expanded_value_css_text(&longhands[1]), "solid");
    assert_eq!(expanded_value_css_text(&longhands[2]), "initial");
}

#[test]
fn expands_supported_css_wide_outline_shorthand_to_all_longhands() {
    let value = declaration_value("outline: inherit");
    let expansion = expand_shorthand_declaration(ShorthandId::Outline, &value)
        .expect("outline shorthand expansion");

    for longhand in expansion.longhands() {
        let parsed = parse_specified_declaration_value(longhand.property(), longhand.value())
            .expect("expanded CSS-wide longhand must parse");
        assert_eq!(parsed.to_css_text(), "inherit");
        assert!(parsed.css_wide_keyword().is_some());
    }
}

#[test]
fn rejects_invalid_outline_shorthand_atomically_before_expansion() {
    for declaration in [
        "outline: 1px 2px",
        "outline: dashed",
        "outline: rgb(1, 2, 3)",
    ] {
        let error = match expand_shorthand_declaration(
            ShorthandId::Outline,
            &declaration_value(declaration),
        ) {
            Ok(_) => panic!("expected shorthand rejection for {declaration}"),
            Err(error) => error,
        };

        assert_eq!(error.shorthand(), ShorthandId::Outline);
    }
}

#[test]
fn rejects_unsupported_css_wide_outline_shorthand_with_dedicated_error() {
    for keyword in ["revert", "revert-layer"] {
        let error = expand_shorthand_declaration(
            ShorthandId::Outline,
            &declaration_value(&format!("outline: {keyword}")),
        )
        .expect_err("unsupported CSS-wide shorthand must be rejected");

        assert_eq!(
            error.kind(),
            &ShorthandExpansionErrorKind::UnsupportedCssWideKeyword
        );
    }
}

#[test]
fn parses_unitless_zero_as_specified_length_without_computing_it() {
    let width = parse(PropertyId::Width, "width: 0");
    let SpecifiedValue::LengthPercentageOrAuto(SpecifiedLengthPercentageOrAuto::LengthPercentage(
        value,
    )) = width.value()
    else {
        panic!("expected length-percentage-or-auto length");
    };
    let CssLengthPercentageValue::Length(length) = value.value() else {
        panic!("expected length core value");
    };

    assert_eq!(length.number(), "0");
    assert_eq!(length.numeric_value(), 0.0);
    assert_eq!(length.unit(), SpecifiedLengthUnit::UnitlessZero);
    assert_eq!(width.to_css_text(), "0");
}

#[test]
fn parses_percentages_for_supported_sizing_properties_without_resolving_them() {
    let width = parse(PropertyId::Width, "width: 50%");
    let SpecifiedValue::LengthPercentageOrAuto(SpecifiedLengthPercentageOrAuto::LengthPercentage(
        value,
    )) = width.value()
    else {
        panic!("expected width percentage");
    };
    let CssLengthPercentageValue::Percentage(percentage) = value.value() else {
        panic!("expected percentage core value");
    };

    assert_eq!(percentage.number(), "50");
    assert_eq!(percentage.numeric_value(), 50.0);
    assert_eq!(width.to_css_text(), "50%");

    let max_width = parse(PropertyId::MaxWidth, "max-width: 25%");
    assert_eq!(max_width.to_css_text(), "25%");
}

#[test]
fn rejects_values_that_do_not_match_the_property_specified_shape() {
    assert_eq!(
        parse_error(PropertyId::Display, "display: masonry"),
        SpecifiedValueParseErrorKind::UnsupportedDisplayKeyword
    );
    assert_eq!(
        parse_error(PropertyId::Display, "display: inline inline-flex"),
        SpecifiedValueParseErrorKind::UnexpectedComponentCount
    );
    assert_eq!(
        parse_error(PropertyId::BorderTopStyle, "border-top-style: auto"),
        SpecifiedValueParseErrorKind::UnsupportedKeyword
    );
    assert_eq!(
        parse_error(PropertyId::OutlineStyle, "outline-style: dashed"),
        SpecifiedValueParseErrorKind::UnsupportedKeyword
    );
    assert_eq!(
        parse_error(PropertyId::OutlineStyle, "outline-style: auto"),
        SpecifiedValueParseErrorKind::UnsupportedKeyword
    );
    assert_eq!(
        parse_error(PropertyId::OutlineWidth, "outline-width: -1px"),
        SpecifiedValueParseErrorKind::NegativeLengthNotAllowed
    );
    assert_eq!(
        parse_error(PropertyId::Width, "width: none"),
        SpecifiedValueParseErrorKind::UnsupportedKeyword
    );
    assert_eq!(
        parse_error(PropertyId::MaxWidth, "max-width: auto"),
        SpecifiedValueParseErrorKind::UnsupportedKeyword
    );
    assert_eq!(
        parse_error(PropertyId::Width, "width: -1px"),
        SpecifiedValueParseErrorKind::NegativeLengthNotAllowed
    );
    assert_eq!(
        parse_error(PropertyId::Width, "width: 1"),
        SpecifiedValueParseErrorKind::NonZeroUnitlessLength
    );
    assert_eq!(
        parse_error(PropertyId::Color, "color: rgb(1, 2, 3)"),
        SpecifiedValueParseErrorKind::UnsupportedFunction
    );
    assert_eq!(
        parse_error(PropertyId::Color, "color: #abcd"),
        SpecifiedValueParseErrorKind::InvalidHexColor
    );
    assert_eq!(
        parse_error(PropertyId::Color, "color: red blue"),
        SpecifiedValueParseErrorKind::UnexpectedComponentCount
    );
    assert_eq!(
        parse_error(PropertyId::Overflow, "overflow: overlay"),
        SpecifiedValueParseErrorKind::UnsupportedOverflowKeyword
    );
    assert_eq!(
        parse_error(PropertyId::Position, "position: center"),
        SpecifiedValueParseErrorKind::UnsupportedPositionKeyword
    );
    assert_eq!(
        parse_error(PropertyId::ZIndex, "z-index: 1.5"),
        SpecifiedValueParseErrorKind::InvalidInteger
    );
    assert_eq!(
        parse_error(PropertyId::ZIndex, "z-index: 1px"),
        SpecifiedValueParseErrorKind::UnsupportedComponent
    );
    assert_eq!(
        parse_error(PropertyId::ZIndex, "z-index: top"),
        SpecifiedValueParseErrorKind::UnsupportedKeyword
    );
    assert_eq!(
        parse_error(
            PropertyId::TextDecorationLine,
            "text-decoration-line: spelling-error"
        ),
        SpecifiedValueParseErrorKind::UnsupportedKeyword
    );
    assert_eq!(
        parse_error(
            PropertyId::TextDecorationLine,
            "text-decoration-line: underline underline"
        ),
        SpecifiedValueParseErrorKind::UnexpectedComponentCount
    );
}

#[test]
fn rejects_unsupported_or_malformed_core_value_categories_deterministically() {
    assert_eq!(
        parse_error(PropertyId::Width, "width: calc(1px + 2px)"),
        SpecifiedValueParseErrorKind::UnsupportedFunction
    );
    assert_eq!(
        parse_error(PropertyId::Color, "color: url(foo)"),
        SpecifiedValueParseErrorKind::UnsupportedUrl
    );
    assert_eq!(
        parse_error(PropertyId::Color, "color: \"red\""),
        SpecifiedValueParseErrorKind::UnsupportedString
    );
    assert_eq!(
        parse_error(PropertyId::Width, "width: 1em"),
        SpecifiedValueParseErrorKind::UnsupportedLengthUnit
    );
    assert_eq!(
        parse_error(PropertyId::ZIndex, "z-index: 2147483648"),
        SpecifiedValueParseErrorKind::IntegerOutOfRange
    );
}

#[test]
fn specified_value_parser_enforces_component_limits_before_shape_parsing() {
    let mut value = declaration_value("color: red");
    let component = value
        .components
        .first()
        .expect("representative value component")
        .clone();
    value.components = vec![component; 3];

    let error = parse_specified_value_with_limits(
        PropertyId::Color,
        &value,
        &SpecifiedValueLimits {
            max_components_per_value: 2,
        },
    )
    .expect_err("specified value parser must reject over-limit component vectors");

    assert_eq!(
        error.kind(),
        SpecifiedValueParseErrorKind::ResourceLimitExceeded
    );
}

#[test]
fn supported_property_metadata_matches_emitted_specified_value_kinds() {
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
            property.metadata().specified_value,
            PropertySpecifiedValueKind::Visual(_)
        )
    }) {
        let (_, declaration) = representative
            .iter()
            .copied()
            .find(|(candidate, _)| *candidate == property)
            .unwrap_or_else(|| panic!("missing representative for {}", property.name()));
        let value = parse(property, declaration);
        assert_eq!(
            value.kind(),
            property.metadata().specified_value,
            "{}",
            property.name()
        );
    }
}

#[test]
fn viewport_length_grammar_and_signs_follow_the_registry() {
    for name in [
        "margin-top",
        "margin-bottom",
        "margin-left",
        "margin-right",
        "padding-top",
        "padding-bottom",
        "padding-left",
        "padding-right",
        "border-top-width",
        "border-bottom-width",
        "border-left-width",
        "border-right-width",
        "outline-width",
        "font-size",
        "width",
        "height",
        "min-width",
        "max-width",
    ] {
        let id = property_registry().lookup_id(name).unwrap();
        for unit in ["vw", "vh", "vmin", "vmax"] {
            let declaration = format!("{name}:1.25e1{}", unit.to_ascii_uppercase());
            assert_eq!(
                parse(id, &declaration).to_css_text(),
                format!("1.25e1{unit}")
            );
        }
        let negative = format!("{name}:-2vh");
        if name.starts_with("margin-") {
            assert_eq!(parse(id, &negative).to_css_text(), "-2vh");
        } else {
            for value in ["-2vh", "-1e-999vw"] {
                assert_eq!(
                    parse_error(id, &format!("{name}:{value}")),
                    SpecifiedValueParseErrorKind::NegativeLengthNotAllowed
                );
            }
        }
        assert_eq!(
            parse(id, &format!("{name}:-0.00e3vw")).to_css_text(),
            "-0.00e3vw"
        );
    }
    assert_eq!(
        parse(PropertyId::Width, r"width:2\76 W").to_css_text(),
        "2vw"
    );
    for unit in [
        "svw", "svh", "svmin", "svmax", "lvw", "lvh", "lvmin", "lvmax", "dvw", "dvh", "dvmin",
        "dvmax", "vwx", "vi", "vb",
    ] {
        assert_eq!(
            parse_error(PropertyId::Width, &format!("width:1{unit}")),
            SpecifiedValueParseErrorKind::UnsupportedLengthUnit
        );
        assert!(
            expand_shorthand_declaration(
                ShorthandId::Outline,
                &declaration_value(&format!("outline:red 1{unit} solid"))
            )
            .is_err()
        );
    }
    for value in ["1vw junk", "1 vw", "1e999vh", r"2v\0 w"] {
        parse_error(PropertyId::Width, &format!("width:{value}"));
    }
}

#[test]
fn ao2_advanced_layout_values_reject_invalid_grammars_and_ranges() {
    for declaration in [
        "flex-direction: vertical",
        "flex-wrap: wrap nowrap",
        "flex-grow: 1e39",
        "flex-shrink: -1e-999",
        "flex-basis: -5%",
        "order: 2.5",
        "justify-content: baseline",
        "align-content: left",
        "align-items: auto",
        "align-self: safe stretch",
        "row-gap: -1px",
        "column-gap: 1e39%",
        "grid-template-columns: minmax(1fr, 20px)",
        "grid-template-rows: repeat(2, repeat(2, 1fr))",
        "grid-template-rows: repeat(512, auto 1fr) 1px",
        "grid-template-areas: \"A A\" \"a\"",
        "grid-template-areas: \"x | y\"",
        "grid-auto-columns: none",
        "grid-auto-rows: 1e-999",
        "grid-auto-flow: row column",
        "grid-row-start: 0",
        "grid-row-end: span -2",
        "grid-row-end: Main span 3",
        "grid-row-end: 3 span Main",
        "grid-column-start: span",
        "grid-column-end: 2 default",
        "table-layout: auto fixed",
        "border-collapse: solid",
        "border-spacing: 10px 20%",
        "caption-side: middle",
        "empty-cells: none",
        "column-width: 20%",
        "column-count: 0",
        "column-fill: fill",
        "column-rule-width: -2px",
        "column-rule-style: thick",
        "column-rule-color: inherit red",
        "display: inline table-row",
    ] {
        let (name, _) = declaration.split_once(':').unwrap();
        let property = PropertyId::from_name(name).unwrap();
        assert!(
            parse_specified_declaration_value(property, &declaration_value(declaration)).is_err(),
            "accepted {declaration}"
        );
    }

    for declaration in [
        "flex-flow: column column-reverse",
        "flex: auto initial",
        "gap: initial 2px",
        "grid-gap: 2px -2px",
        "grid-row-gap: 2px 3px",
        "grid-column-gap: nonsense",
        "grid-row: 2 /",
        "grid-column: / 2",
        "grid-area: a / b / c / d / e",
        "columns: 3 4",
        "column-rule: solid dotted",
    ] {
        let (name, _) = declaration.split_once(':').unwrap();
        let shorthand = ShorthandId::from_name(name).unwrap();
        assert!(
            expand_shorthand_declaration(shorthand, &declaration_value(declaration)).is_err(),
            "accepted {declaration}"
        );
    }
}

#[test]
fn ao2_table_display_keywords_are_individually_typed() {
    for (keyword, expected) in [
        ("table", SpecifiedDisplayKeyword::Table),
        ("inline-table", SpecifiedDisplayKeyword::InlineTable),
        ("table-row-group", SpecifiedDisplayKeyword::TableRowGroup),
        (
            "table-header-group",
            SpecifiedDisplayKeyword::TableHeaderGroup,
        ),
        (
            "table-footer-group",
            SpecifiedDisplayKeyword::TableFooterGroup,
        ),
        ("table-row", SpecifiedDisplayKeyword::TableRow),
        (
            "table-column-group",
            SpecifiedDisplayKeyword::TableColumnGroup,
        ),
        ("table-column", SpecifiedDisplayKeyword::TableColumn),
        ("table-cell", SpecifiedDisplayKeyword::TableCell),
        ("table-caption", SpecifiedDisplayKeyword::TableCaption),
    ] {
        let value = parse(PropertyId::Display, &format!("display: {keyword}"));
        let SpecifiedValue::Display(display) = value.value() else {
            panic!("expected display")
        };
        assert_eq!(display.keyword(), expected);
    }
}

#[test]
fn ao2_diagnostic_value_serialization_stops_at_the_writer_limit() {
    use std::fmt::{self, Write};

    struct Bounded {
        text: String,
        remaining: usize,
    }

    impl Write for Bounded {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            self.remaining = self.remaining.checked_sub(text.len()).ok_or(fmt::Error)?;
            self.text.push_str(text);
            Ok(())
        }
    }

    let declaration = declaration_value(&format!("grid-column-start: {}", "GridLine".repeat(512)));
    let value = crate::CascadeSpecifiedValue::parse(PropertyId::GridColumnStart, &declaration)
        .expect("valid Grid line");
    let mut out = Bounded {
        text: String::new(),
        remaining: 32,
    };
    assert!(value.write_css_text(&mut out).is_err());
    assert_eq!(out.text, "GridLine".repeat(4));

    let declaration = declaration_value(&format!("grid-template-columns: {}", "1fr ".repeat(512)));
    let value = crate::CascadeSpecifiedValue::parse(PropertyId::GridTemplateColumns, &declaration)
        .expect("valid explicit track list");
    let mut out = Bounded {
        text: String::new(),
        remaining: 32,
    };
    assert!(value.write_css_text(&mut out).is_err());
    assert_eq!(out.text, "1fr ".repeat(8));

    let row = format!("\"{}\"", "a ".repeat(64));
    let declaration =
        declaration_value(&format!("grid-template-areas: {}", vec![row; 64].join(" ")));
    let value = crate::CascadeSpecifiedValue::parse(PropertyId::GridTemplateAreas, &declaration)
        .expect("valid maximum-size area matrix");
    let mut out = Bounded {
        text: String::new(),
        remaining: 33,
    };
    assert!(value.write_css_text(&mut out).is_err());
    assert_eq!(out.text, format!("\"{}", "a ".repeat(16)));
}
