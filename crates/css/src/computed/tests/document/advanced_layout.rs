use super::*;
use crate::{BreakInside, ComputedStyleInvalidationImpact, values::*};

fn show(style: &ComputedStyle, name: &str) -> String {
    style
        .get(PropertyId::from_name(name).unwrap())
        .value()
        .to_debug_label()
}

#[test]
fn ao2_flex_and_gap_shorthands_expand_into_typed_cascade_winners() {
    let dom = document_element(
        "main",
        vec![],
        vec![element(
            "div",
            vec![("style", Some("grid-column-gap: 9px !important"))],
            vec![],
        )],
    );
    let css = stylesheet(
        r"div {
            display: INLINE f\6c ex;
            flex-flow: wrap column-reverse;
            flex: 2 0 25%;
            gap: 3px 4%; grid-row-gap: 8px;
            justify-content: space-between;
            align-items: safe end;
            align-self: last baseline;
            order: -5;
            flex-flow: row wrap nowrap !important;
            flex: 3 10px 1 !important;
            gap: initial 6px !important;
        }",
    );
    let computed = compute_document_styles(&dom, &[css]).unwrap();
    let style = computed.entries()[1].style();
    assert_eq!(style.display(), Display::InlineFlex);
    assert_eq!(
        style.get(PropertyId::FlexBasis).value(),
        ComputedValue::AdvancedLayout(AdvancedLayoutValue::FlexBasis(FlexBasis::LengthPercentage(
            LengthPercentage::Percentage(Percentage::from_percent(25.).unwrap())
        )))
    );
    for (name, value) in [
        ("flex-direction", "column-reverse"),
        ("flex-wrap", "wrap"),
        ("flex-grow", "2"),
        ("flex-shrink", "0"),
        ("row-gap", "8px"),
        ("column-gap", "9px"),
        ("justify-content", "space-between"),
        ("align-items", "safe end"),
        ("align-self", "last baseline"),
        ("order", "-5"),
    ] {
        assert_eq!(show(style, name), value, "{name}");
    }
}

#[test]
fn ao2_flex_shorthand_uses_initial_and_shorthand_specific_defaults() {
    let dom = document_element("div", vec![], vec![]);
    for (authored, expected) in [
        ("initial", ["0", "1", "auto"]),
        ("0", ["0", "1", "0px"]),
        ("none", ["0", "0", "auto"]),
        ("auto", ["1", "1", "auto"]),
        ("10px", ["1", "1", "10px"]),
        ("10px 2 3", ["2", "3", "10px"]),
        ("2 3 0", ["2", "3", "0px"]),
        ("2 auto", ["2", "1", "auto"]),
    ] {
        let css = stylesheet(&format!("div {{ flex: {authored} }}"));
        let computed = compute_document_styles(&dom, &[css]).unwrap();
        let style = computed.entries()[0].style();
        assert_eq!(
            ["flex-grow", "flex-shrink", "flex-basis"].map(|name| show(style, name)),
            expected,
            "{authored}"
        );
    }
}

#[test]
fn ao2_grid_preserves_track_sizes_area_rectangles_and_named_line_defaults() {
    let dom = document_element("main", vec![], vec![element("div", vec![], vec![])]);
    let css = stylesheet(
        r#"div {
            display: grid inline;
            grid-template-columns: repeat(2, minmax(10px, 1fr) 20%) fit-content(180px);
            grid-template-rows: max-content auto;
            grid-template-areas: "Head Head" "body .";
            grid-auto-columns: 2fr 5px;
            grid-auto-rows: 12px;
            grid-auto-flow: dense column;
            grid-area: Head / Body;
            grid-column: span 2 / -1;
            grid-row: 0 / 3 !important;
            grid-row: 2 span Head / 3 !important;
            grid-template-areas: "Head Head" "Head ." !important;
            grid-template-columns: repeat(1025, 1fr) !important;
        }"#,
    );
    let computed = compute_document_styles(&dom, &[css]).unwrap();
    let style = computed.entries()[1].style();
    assert_eq!(style.display(), Display::InlineGrid);
    let ComputedValue::AdvancedLayout(AdvancedLayoutValue::GridAreas(Some(areas))) =
        style.get(PropertyId::GridTemplateAreas).value()
    else {
        panic!("expected computed grid areas")
    };
    assert_eq!((areas.rows(), areas.columns()), (2, 2));
    assert_eq!(
        areas.areas()[0],
        GridArea {
            name: "Head".into(),
            rows: 0..1,
            columns: 0..2
        }
    );
    assert_eq!(
        areas.areas()[1],
        GridArea {
            name: "body".into(),
            rows: 1..2,
            columns: 0..1
        }
    );
    let ComputedValue::AdvancedLayout(AdvancedLayoutValue::GridTracks(GridTracks::List(tracks))) =
        style.get(PropertyId::GridTemplateColumns).value()
    else {
        panic!("expected computed grid tracks")
    };
    let GridTrackListItem::Repeat {
        count: 2,
        tracks: pattern,
    } = &tracks[0]
    else {
        panic!("expected compact repeat")
    };
    assert_eq!(
        pattern[0],
        GridTrack::MinMax(
            GridTrackBreadth::LengthPercentage(LengthPercentage::Length(Length::Px(10.))),
            GridTrackMaximum::Fraction(1.),
        )
    );
    assert_eq!(
        pattern[1],
        GridTrack::Breadth(GridTrackMaximum::Breadth(
            GridTrackBreadth::LengthPercentage(LengthPercentage::Percentage(
                Percentage::from_percent(20.).unwrap()
            ))
        ))
    );
    for (name, value) in [
        ("grid-auto-columns", "2fr 5px"),
        ("grid-auto-rows", "12px"),
        ("grid-auto-flow", "column dense"),
        ("grid-row-start", "Head"),
        ("grid-row-end", "Head"),
        ("grid-column-start", "span 2"),
        ("grid-column-end", "-1"),
    ] {
        assert_eq!(show(style, name), value, "{name}");
    }
}

#[test]
fn ao2_table_and_multicol_defaults_inheritance_and_rule_width() {
    let dom = document_element(
        "div",
        vec![],
        vec![
            element("p", vec![], vec![]),
            element("section", vec![], vec![]),
        ],
    );
    let css = stylesheet(
        r"div {
            display: table; table-layout: fixed;
            border-spacing: 8px 4px; border-collapse: collapse; caption-side: bottom; empty-cells: hide;
            columns: 200px 3; column-fill: auto;
            column-rule: #0f0 thick dashed;
            column-rule: red red !important;
            columns: 4 5 !important;
            break-inside: avoid-column;
        }
        p {
            columns: inherit; column-rule: inherit;
            border-spacing: initial; empty-cells: unset;
        }
        section { columns: auto; column-rule-width: 20px; column-rule-style: hidden; }",
    );
    let computed = compute_document_styles(&dom, &[css]).unwrap();
    let parent = computed.entries()[0].style();
    let child = computed.entries()[1].style();
    let reset = computed.entries()[2].style();

    assert_eq!(parent.display(), Display::Table);
    assert_eq!(parent.break_inside(), BreakInside::AvoidColumn);
    assert_eq!(child.break_inside(), BreakInside::Auto);
    for (style, cases) in [
        (
            parent,
            [
                ("table-layout", "fixed"),
                ("border-spacing", "8px 4px"),
                ("empty-cells", "hide"),
                ("column-count", "3"),
                ("column-width", "200px"),
                ("column-fill", "auto"),
                ("column-rule-width", "5px"),
                ("column-rule-color", "rgba(0, 255, 0, 255)"),
                ("border-collapse", "collapse"),
                ("caption-side", "bottom"),
            ],
        ),
        (
            child,
            [
                ("table-layout", "auto"),
                ("border-spacing", "0px 0px"),
                ("empty-cells", "hide"),
                ("column-count", "3"),
                ("column-width", "200px"),
                ("column-fill", "balance"),
                ("column-rule-width", "5px"),
                ("column-rule-color", "rgba(0, 255, 0, 255)"),
                ("border-collapse", "collapse"),
                ("caption-side", "bottom"),
            ],
        ),
        (
            reset,
            [
                ("table-layout", "auto"),
                ("border-spacing", "8px 4px"),
                ("empty-cells", "hide"),
                ("column-count", "auto"),
                ("column-width", "auto"),
                ("column-fill", "balance"),
                ("column-rule-width", "0px"),
                ("column-rule-color", "currentcolor"),
                ("border-collapse", "collapse"),
                ("caption-side", "bottom"),
            ],
        ),
    ] {
        for (name, value) in cases {
            assert_eq!(show(style, name), value, "{name}");
        }
    }

    assert_eq!(show(&ComputedStyle::initial(), "column-rule-width"), "0px");
}

#[test]
fn ao2_invalidation_projects_layout_intrinsic_fragmentation_and_paint_impact() {
    let dom = document_element("div", vec![], vec![]);
    let before = ComputedStyle::initial();
    for (declaration, impact) in [
        ("order: 2", ComputedStyleInvalidationImpact::LayoutAffecting),
        (
            "grid-template-columns: 1fr",
            ComputedStyleInvalidationImpact::LayoutAffecting,
        ),
        (
            "border-spacing: 3px",
            ComputedStyleInvalidationImpact::LayoutAffecting,
        ),
        (
            "column-width: 48px",
            ComputedStyleInvalidationImpact::LayoutAffecting,
        ),
        (
            "column-fill: auto",
            ComputedStyleInvalidationImpact::LayoutAffecting,
        ),
        (
            "column-rule: red solid 2px",
            ComputedStyleInvalidationImpact::PaintOnly,
        ),
        (
            "column-rule-width: 2px",
            ComputedStyleInvalidationImpact::NoVisualImpact,
        ),
        (
            "empty-cells: hide",
            ComputedStyleInvalidationImpact::LayoutAffecting,
        ),
    ] {
        let css = stylesheet(&format!("div {{ display: initial; {declaration} }}"));
        let computed = compute_document_styles(&dom, &[css]).unwrap();
        assert_eq!(
            computed.entries()[0]
                .style()
                .invalidation_impact_against(&before),
            impact,
            "{declaration}"
        );
    }
    for property in [
        PropertyId::FlexBasis,
        PropertyId::ColumnGap,
        PropertyId::BorderSpacing,
        PropertyId::GridTemplateRows,
    ] {
        assert!(
            property
                .metadata()
                .invalidation_impact
                .affects_intrinsic_size(),
            "{}",
            property.name()
        );
    }
    for property in [
        PropertyId::ColumnCount,
        PropertyId::ColumnFill,
        PropertyId::ColumnWidth,
        PropertyId::ColumnGap,
        PropertyId::BreakInside,
    ] {
        assert!(
            property
                .metadata()
                .invalidation_impact
                .affects_fragmentation(),
            "{}",
            property.name()
        );
    }
    assert!(
        PropertyId::Order
            .metadata()
            .invalidation_impact
            .affects_paint_order()
    );
}

#[test]
fn ao2_blockification_is_computed_before_inheritance_and_layout() {
    let dom = document_element(
        "main",
        vec![],
        vec![
            element(
                "article",
                vec![],
                vec![
                    element("span", vec![], vec![]),
                    element("p", vec![], vec![]),
                ],
            ),
            element("section", vec![], vec![element("aside", vec![], vec![])]),
            element("footer", vec![], vec![]),
        ],
    );
    let css = stylesheet(
        "main { display: inline-grid }
         article { display: inline-table }
         article span { display: inline-grid; position: absolute }
         article p { display: table-cell; position: fixed }
         section { display: block }
         section aside { display: inline-flex; float: left }
         footer { display: inherit }",
    );
    let computed = compute_document_styles(&dom, &[css]).unwrap();
    let expectations = [
        ("main", Display::Grid),
        ("article", Display::Table),
        ("span", Display::Grid),
        ("p", Display::Block),
        ("section", Display::Block),
        ("aside", Display::Flex),
        ("footer", Display::Grid),
    ];
    for (entry, (name, display)) in computed.entries().iter().zip(expectations) {
        assert_eq!(entry.element_name(), name);
        assert_eq!(entry.style().display(), display, "{name}");
    }

    let dom = document_element(
        "main",
        vec![],
        vec![element(
            "div",
            vec![],
            vec![element("span", vec![], vec![])],
        )],
    );
    let css =
        stylesheet("div { display: inline-grid; position: absolute } span { display: inherit }");
    let computed = compute_document_styles(&dom, &[css]).unwrap();
    assert_eq!(computed.entries()[1].style().display(), Display::Grid);
    assert_eq!(computed.entries()[2].style().display(), Display::Grid);
}
