use super::support::{
    document_element, element, matching_environment, normalized_value, stylesheet,
};
use crate::{
    ComputedDocumentStyle, ComputedDocumentStyleInvalidationImpact, ComputedValue, Length,
    PropertyId, Rule, SpecifiedValueLimits, compute_document_styles, parse_specified_value,
    parse_specified_value_with_limits,
    values::{FontFamily, FontWeight, GenericFontFamily, LineHeight},
};

#[test]
fn am2_typography_parses_and_computes_supported_values() {
    for (property, authored, expected) in [
        (
            PropertyId::FontFamily,
            r#""Serif", Acme/**/Sans, S\45 RIF"#,
            r#""Serif", "Acme Sans", serif"#,
        ),
        (
            PropertyId::FontFamily,
            r#""Acme, Inc.", mono\73 pace"#,
            r#""Acme, Inc.", monospace"#,
        ),
        (PropertyId::FontSize, "21PX", "21px"),
        (PropertyId::FontWeight, "bold", "700"),
        (PropertyId::FontWeight, "1", "1"),
        (PropertyId::FontWeight, "1000", "1000"),
        (PropertyId::FontWeight, "612.5", "612.5"),
        (PropertyId::FontStyle, "OBLIQUE", "oblique"),
        (PropertyId::LineHeight, "normal", "normal"),
        (PropertyId::LineHeight, "0", "0"),
        (PropertyId::LineHeight, "1.25", "1.25"),
        (PropertyId::LineHeight, "20px", "20px"),
        (PropertyId::LineHeight, "150%", "24px"),
        (PropertyId::WhiteSpace, "break-spaces", "break-spaces"),
        (PropertyId::TextAlign, "end", "end"),
        (PropertyId::VerticalAlign, "baseline", "baseline"),
        (PropertyId::VerticalAlign, "TOP", "top"),
        (PropertyId::VerticalAlign, "bottom", "bottom"),
        (PropertyId::TextTransform, "capitalize", "capitalize"),
        (PropertyId::OverflowWrap, "anywhere", "anywhere"),
        (PropertyId::WordBreak, "keep-all", "keep-all"),
        (PropertyId::TextDecorationLine, "underline", "underline"),
    ] {
        let value = normalized_value(property, &format!("{}: {authored}", property.name()));
        assert_eq!(value.to_debug_label(), expected, "{}", property.name());
    }
}

#[test]
fn am2_typography_rejects_malformed_and_unsupported_values() {
    for (property, authored) in [
        (PropertyId::FontFamily, "serif,"),
        (PropertyId::FontFamily, ", serif"),
        (PropertyId::FontFamily, "serif,, monospace"),
        (PropertyId::FontFamily, "serif, inherit"),
        (PropertyId::FontFamily, r#""Acme" Sans"#),
        (PropertyId::FontFamily, "sans-serif 42"),
        (PropertyId::FontSize, "-1px"),
        (PropertyId::FontWeight, "0.5"),
        (PropertyId::FontWeight, "1000.5"),
        (PropertyId::FontWeight, "bold italic"),
        (PropertyId::FontStyle, "italic oblique"),
        (PropertyId::LineHeight, "-1"),
        (PropertyId::LineHeight, "-1px"),
        (PropertyId::LineHeight, "-5%"),
        (PropertyId::LineHeight, "1e90"),
        (PropertyId::LineHeight, "10px 20px"),
        (PropertyId::WhiteSpace, "pre nowrap"),
        (PropertyId::TextAlign, "top"),
        (PropertyId::VerticalAlign, "middle"),
        (PropertyId::VerticalAlign, "top bottom"),
        (PropertyId::VerticalAlign, "2px"),
        (PropertyId::TextTransform, "capitalize lowercase"),
        (PropertyId::OverflowWrap, "keep-all"),
        (PropertyId::WordBreak, "anywhere"),
        (PropertyId::TextDecorationLine, "none underline"),
    ] {
        let parsed = stylesheet(&format!("div {{ {}: {authored} }}", property.name()));
        let Rule::Style(rule) = &parsed.stylesheet.rules[0] else {
            panic!("style rule");
        };
        let value = &rule.declarations.declarations[0].value;
        assert!(
            parse_specified_value(property, value).is_err(),
            "{}: {authored}",
            property.name()
        );
    }

    let parsed = stylesheet("div { font-family: serif, monospace }");
    let Rule::Style(rule) = &parsed.stylesheet.rules[0] else {
        panic!("style rule");
    };
    let value = &rule.declarations.declarations[0].value;
    let limits = SpecifiedValueLimits {
        max_components_per_value: 2,
    };
    let error = parse_specified_value_with_limits(PropertyId::FontFamily, value, &limits)
        .expect_err("font-family must honor the declaration component limit");
    assert_eq!(
        error.kind(),
        crate::SpecifiedValueParseErrorKind::ResourceLimitExceeded
    );
}

fn compute(css: &str) -> ComputedDocumentStyle {
    let dom = document_element(
        "main",
        vec![],
        vec![
            element("span", vec![], vec![]),
            element("em", vec![], vec![]),
        ],
    );
    compute_document_styles(&dom, matching_environment(), &[stylesheet(css)])
        .expect("computed typography")
}

#[test]
fn am2_cascade_inherits_typed_typography_and_resets_noninherited_decoration() {
    let document = compute(
        r#"main {
             font-family: "serif", Example Sans, monospace;
             font-size: 20px;
             font-style: italic;
             font-weight: 612.5;
             line-height: 150%;
             white-space: pre-wrap;
             text-align: center;
             overflow-wrap: anywhere;
             word-break: keep-all;
             text-transform: uppercase;
             text-decoration-line: underline;
           }
           span { font-size: 10px; font-family: inherit; font-weight: -1; line-height: -3; }
           em { font-family: initial; line-height: 1.5; text-decoration-line: inherit; }"#,
    );
    let main = document.entries()[0].style();
    let span = document.entries()[1].style();
    let em = document.entries()[2].style();
    for property in [
        PropertyId::FontFamily,
        PropertyId::FontStyle,
        PropertyId::FontWeight,
        PropertyId::LineHeight,
        PropertyId::WhiteSpace,
        PropertyId::TextAlign,
        PropertyId::OverflowWrap,
        PropertyId::WordBreak,
        PropertyId::TextTransform,
    ] {
        assert_eq!(
            span.get(property),
            main.get(property),
            "{}",
            property.name()
        );
    }

    assert_eq!(
        span.font_families(),
        [
            FontFamily::Named("serif".to_owned()),
            FontFamily::Named("Example Sans".to_owned()),
            FontFamily::Generic(GenericFontFamily::Monospace),
        ]
    );
    assert_eq!(span.font_weight(), FontWeight::from_number(612.5).unwrap());
    assert_eq!(span.font_size(), Length::Px(10.));
    assert_eq!(span.line_height(), LineHeight::Length(Length::Px(30.)));
    assert_eq!(em.line_height(), LineHeight::Number(1.5));
    assert_eq!(
        em.font_families(),
        [FontFamily::Generic(GenericFontFamily::SansSerif)]
    );
    assert_eq!(
        span.text_decoration_line(),
        crate::TextDecorationLines::NONE
    );
    assert_eq!(
        em.text_decoration_line(),
        crate::TextDecorationLines::UNDERLINE
    );

    let document = compute("main { font-size: 20px; line-height: 1.5 } span { font-size: 10px }");
    assert_eq!(
        document.entries()[1].style().line_height(),
        LineHeight::Number(1.5)
    );
}

#[test]
fn am2_typography_projects_invalidation_per_property() {
    use ComputedDocumentStyleInvalidationImpact::{LayoutAffecting, NoVisualImpact, PaintOnly};
    let previous = compute("");
    for declaration in [
        "font-family: monospace",
        "font-size: 17px",
        "font-style: italic",
        "font-weight: 600",
        "line-height: 1.5",
        "white-space: pre",
        "text-align: right",
        "vertical-align: bottom",
        "text-transform: uppercase",
        "overflow-wrap: break-word",
        "word-break: break-all",
    ] {
        let current = compute(&format!("main {{ {declaration} }}"));
        assert_eq!(
            current.invalidation_impact_against(&previous),
            LayoutAffecting,
            "{declaration}"
        );
    }
    for declaration in ["color: red", "text-decoration-line: underline"] {
        let current = compute(&format!("main {{ {declaration} }}"));
        assert_eq!(
            current.invalidation_impact_against(&previous),
            PaintOnly,
            "{declaration}"
        );
    }

    let equivalent = compute("main { font-family: sans-serif; font-weight: normal }");
    let initial = previous.entries()[0].style();
    assert_eq!(
        initial.get(PropertyId::FontWeight).value(),
        ComputedValue::FontWeight(FontWeight::NORMAL)
    );
    assert_eq!(
        equivalent.invalidation_impact_against(&previous),
        NoVisualImpact
    );
}

#[test]
fn am2_legacy_style_resolves_line_height_after_font_size() {
    let style = crate::computed::compute_style(
        None,
        &[
            ("line-height".to_owned(), "150%".to_owned()),
            ("font-size".to_owned(), "20px".to_owned()),
        ],
        None,
    );
    assert_eq!(style.line_height(), LineHeight::Length(Length::Px(30.)));
}

#[test]
fn am8_vertical_align_defaults_to_baseline_and_allows_explicit_inheritance() {
    use crate::values::VerticalAlign;

    let document = compute("main { vertical-align: top } em { vertical-align: inherit }");
    let values = document
        .entries()
        .iter()
        .map(|entry| entry.style().vertical_align())
        .collect::<Vec<_>>();
    assert_eq!(
        values,
        [
            VerticalAlign::Top,
            VerticalAlign::Baseline,
            VerticalAlign::Top
        ]
    );
}

#[test]
fn am9_decoration_longhands_cascade_and_serialize() {
    let document = compute(
        "main {
            color: red;
            text-decoration-line: BLINK line-through /* gap */ overline underline;
            text-decoration-color: #123;
            text-decoration-style: double;
            text-decoration-thickness: 12.5%;
            text-underline-position: from-font;
            text-underline-offset: -12.5%;
        }
        span { color: blue; text-decoration-color: CURRENTCOLOR; text-decoration-line: underline }
        em { text-decoration-color: inherit; text-decoration-style: double; text-decoration-style: wavy }",
    );
    let main = document.entries()[0].style();
    let span = document.entries()[1].style();
    let em = document.entries()[2].style();
    for (property, authored, default) in [
        (
            PropertyId::TextDecorationLine,
            "underline overline line-through blink",
            "none",
        ),
        (
            PropertyId::TextDecorationColor,
            "rgba(17, 34, 51, 255)",
            "currentcolor",
        ),
        (PropertyId::TextDecorationStyle, "double", "solid"),
        (PropertyId::TextDecorationThickness, "12.5%", "auto"),
        (PropertyId::TextUnderlinePosition, "from-font", "from-font"),
        (PropertyId::TextUnderlineOffset, "-12.5%", "-12.5%"),
    ] {
        assert_eq!(
            main.get(property).value().to_debug_label(),
            authored,
            "{property:?}"
        );
        if property != PropertyId::TextDecorationLine {
            assert_eq!(
                span.get(property).value().to_debug_label(),
                default,
                "{property:?}"
            );
        } else {
            assert_eq!(em.get(property).value().to_debug_label(), default);
            assert_eq!(span.get(property).value().to_debug_label(), "underline");
        }
    }
    assert_eq!(span.text_decoration_color(), (0, 0, 255, 255));
    assert_eq!(em.text_decoration_color(), (17, 34, 51, 255));
    assert_eq!(
        em.text_decoration_style(),
        crate::TextDecorationStyle::Double
    );
}

#[test]
fn am9_decoration_rejects_unsupported_and_invalid_values() {
    for (property, authored) in [
        (PropertyId::TextDecorationLine, "none overline"),
        (PropertyId::TextDecorationLine, "blink blink"),
        (PropertyId::TextDecorationLine, "spelling-error"),
        (PropertyId::TextDecorationColor, "url(paint)"),
        (PropertyId::TextDecorationStyle, "dashed"),
        (PropertyId::TextDecorationThickness, "-1px"),
        (PropertyId::TextDecorationThickness, "-1%"),
        (PropertyId::TextDecorationThickness, "2"),
        (PropertyId::TextUnderlinePosition, "under left"),
        (PropertyId::TextUnderlineOffset, "from-font"),
    ] {
        let parsed = stylesheet(&format!("div {{ {}: {authored} }}", property.name()));
        let Rule::Style(rule) = &parsed.stylesheet.rules[0] else {
            panic!("style rule");
        };
        assert!(
            parse_specified_value(property, &rule.declarations.declarations[0].value).is_err(),
            "{}: {authored}",
            property.name()
        );
    }

    let previous = compute("");
    for declaration in [
        "text-decoration-style: double",
        "text-decoration-color: red",
        "text-decoration-thickness: from-font",
        "text-underline-position: under",
        "text-underline-offset: -2px",
    ] {
        let current = compute(&format!("main {{ {declaration} }}"));
        assert_eq!(
            current.invalidation_impact_against(&previous),
            ComputedDocumentStyleInvalidationImpact::PaintOnly,
            "{declaration}",
        );
    }
}
