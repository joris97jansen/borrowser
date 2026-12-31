use super::super::integration::try_resolve_element_subtree_styles_with_limits;
use super::super::{
    StyleResolutionError, StyleResolutionLimit, StyleResolutionLimits, resolve_document_styles,
    resolve_document_styles_debug_snapshot,
    try_resolve_document_styles_incremental_suffix_with_limits,
    try_resolve_document_styles_with_limits,
};
use super::support::{
    document, document_element, element, matching_environment, namespaced_document_element,
    namespaced_element, stylesheet,
};
use crate::{
    CascadePropertyId, CascadeResolutionError, CascadeRuleMatch, CssWideResolvedSource,
    RawRuleIndex, ResolvedValueSource, Rule, SelectorDomBuildError, SelectorDomIndex,
    SelectorMatchability, SelectorMatchingContext, StylesheetCollectionInput,
    StylesheetConditionInput, StylesheetOrder, StylesheetRuleRef, StylesheetSourceId,
    resolve_document_styles_from_cascade_inputs,
};

#[test]
fn ua_namespace_groups_constrain_every_compound_without_constraining_author_rules() {
    let ua = stylesheet(concat!(
        "html > .notice { width: 11px; } ",
        ".notice { height: 12px; } ",
        "* { padding-left: 13px; }",
    ));
    let author = stylesheet("html > .notice { margin-left: 14px; } .notice { color: green; }");
    let dom = namespaced_document_element(
        html::ElementNamespace::Svg,
        "html",
        Vec::new(),
        vec![
            element("div", vec![("class", Some("notice"))], Vec::new()),
            namespaced_element(
                html::ElementNamespace::Svg,
                "div",
                vec![("class", Some("notice"))],
                Vec::new(),
            ),
        ],
    );
    let inputs = [
        StylesheetCollectionInput::user_agent_for_namespace(
            StylesheetSourceId::built_in_user_agent(),
            StylesheetOrder::new(0),
            &ua,
            html::ElementNamespace::Html,
        ),
        StylesheetCollectionInput::author(
            StylesheetSourceId::compatibility_generation_index(0),
            StylesheetOrder::new(1),
            &author,
            StylesheetConditionInput::None,
        ),
    ];
    let resolved =
        resolve_document_styles_from_cascade_inputs(&dom, matching_environment(), &inputs).unwrap();
    assert_eq!(
        resolved.entries()[0].element_namespace(),
        html::ElementNamespace::Svg
    );
    assert_eq!(
        resolved.entries()[1].element_namespace(),
        html::ElementNamespace::Html
    );
    assert_eq!(
        resolved.entries()[2].element_namespace(),
        html::ElementNamespace::Svg
    );
    let html_child = resolved.entries()[1].style();
    let foreign_child = resolved.entries()[2].style();

    assert_eq!(
        html_child
            .get(CascadePropertyId::Width)
            .expect("width")
            .source(),
        &ResolvedValueSource::Initial(crate::InitialStyleValue::AutoKeyword),
        "the foreign lookalike parent must fail the UA html compound"
    );
    assert_eq!(
        html_child
            .get(CascadePropertyId::Height)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("12px"),
        "a typeless UA compound still matches an HTML candidate"
    );
    assert_eq!(
        html_child
            .get(CascadePropertyId::PaddingLeft)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("13px"),
        "a UA universal selector is constrained at its candidate compound"
    );
    assert_eq!(
        html_child
            .get(CascadePropertyId::MarginLeft)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("14px"),
        "author selectors retain their current unconstrained namespace semantics"
    );
    assert_eq!(
        foreign_child
            .get(CascadePropertyId::Height)
            .expect("height")
            .source(),
        &ResolvedValueSource::Initial(crate::InitialStyleValue::AutoKeyword)
    );
    assert_eq!(
        foreign_child
            .get(CascadePropertyId::Color)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("green"),
        "foreign elements remain available to currently supported author matching"
    );
}

#[test]
fn resolve_document_styles_produces_structured_output_without_mutating_dom() {
    let stylesheets = vec![stylesheet(
        "main .hero { color: blue; } div { color: red; }",
    )];
    let dom = document_element(
        "main",
        Vec::new(),
        vec![element("div", vec![("class", Some("hero"))], Vec::new())],
    );

    let resolved = resolve_document_styles(&dom, matching_environment(), &stylesheets)
        .expect("resolved document style");

    let html::Node::Document { children, .. } = &dom else {
        panic!("expected document");
    };
    let html::Node::Element { element } = &children[0] else {
        panic!("expected document element");
    };
    assert!(element.style().is_empty());
    let html::Node::Element { element: child } = &element.children()[0] else {
        panic!("expected child element");
    };
    assert!(child.style().is_empty());

    assert_eq!(resolved.entries().len(), 2);
    assert_eq!(resolved.entries()[0].element_name(), "main");
    assert_eq!(
        resolved.entries()[0].element_namespace(),
        html::ElementNamespace::Html
    );
    assert_eq!(resolved.entries()[1].element_name(), "div");
    assert_eq!(
        resolved.entries()[1]
            .style()
            .get(CascadePropertyId::Color)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("blue")
    );
    assert_eq!(
        resolved.entries()[1]
            .style()
            .get(CascadePropertyId::Display)
            .expect("display")
            .source(),
        &ResolvedValueSource::Initial(crate::InitialStyleValue::DisplayInline)
    );
}

#[test]
fn document_resolution_keeps_parent_child_grandchild_inheritance_symbolic() {
    let stylesheets = vec![stylesheet("section { color: red; }")];
    let dom = document_element(
        "section",
        Vec::new(),
        vec![element(
            "div",
            Vec::new(),
            vec![element("span", Vec::new(), Vec::new())],
        )],
    );

    let resolved = resolve_document_styles(&dom, matching_environment(), &stylesheets)
        .expect("resolved document style");

    assert_eq!(resolved.entries().len(), 3);
    assert_eq!(
        resolved.entries()[0]
            .style()
            .get(CascadePropertyId::Color)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("red")
    );
    for entry in &resolved.entries()[1..] {
        assert_eq!(
            entry
                .style()
                .get(CascadePropertyId::Color)
                .expect("color")
                .source(),
            &ResolvedValueSource::Inherited
        );
    }
}

#[test]
fn isolated_element_subtree_has_no_external_parent_but_inherits_within_projection() {
    let subtree = element(
        "section",
        Vec::new(),
        vec![element(
            "div",
            Vec::new(),
            vec![element("span", Vec::new(), Vec::new())],
        )],
    );
    let html::Node::Element { element: root } = &subtree else {
        panic!("expected element subtree root");
    };

    let resolved = try_resolve_element_subtree_styles_with_limits(
        root,
        matching_environment(),
        &[],
        &StyleResolutionLimits::default(),
    )
    .expect("isolated subtree resolves");

    assert_eq!(resolved.entries().len(), 3);
    assert_eq!(
        resolved.entries()[0]
            .style()
            .get(CascadePropertyId::Color)
            .expect("root color")
            .source(),
        &ResolvedValueSource::Initial(crate::InitialStyleValue::ColorBlack)
    );
    for entry in &resolved.entries()[1..] {
        assert_eq!(
            entry
                .style()
                .get(CascadePropertyId::Color)
                .expect("descendant color")
                .source(),
            &ResolvedValueSource::Inherited
        );
    }
}

#[test]
fn parser_produced_invalid_and_unsupported_rules_are_non_applicable_to_cascade() {
    let sheet = stylesheet(
        "a:hover { color: red; } div::before { color: green; } [lang=] { color: blue; }",
    );
    let dom = element("a", Vec::new(), Vec::new());
    let html::Node::Element { element } = &dom else {
        panic!("expected element subtree root");
    };
    let index = SelectorDomIndex::try_from_element_subtree(element)
        .expect("valid explicit element subtree");
    let context = SelectorMatchingContext::new(&index, matching_environment());
    let element = index.elements().next().expect("indexed element");

    let expected = [
        SelectorMatchability::Unsupported,
        SelectorMatchability::Unsupported,
        SelectorMatchability::Invalid,
    ];
    let mut checked = 0;

    for (rule_index, rule) in sheet.stylesheet.rules.iter().enumerate() {
        let Rule::Style(rule) = rule else {
            continue;
        };

        let outcome = context
            .match_selector_list(element, &rule.selectors)
            .expect("selector matching should not hit a limit");
        assert_eq!(outcome.matchability(), expected[checked]);
        assert!(!outcome.matched_any());

        let rule_match = CascadeRuleMatch::new(
            StylesheetRuleRef::new(
                StylesheetSourceId::compatibility_generation_index(0),
                RawRuleIndex::from_usize(rule_index).expect("test rule index is representable"),
            ),
            outcome,
        );
        assert!(!rule_match.contributes_candidates());
        checked += 1;
    }

    assert_eq!(checked, expected.len());
}

#[test]
fn selector_list_effective_specificity_uses_only_actual_matches_in_cascade() {
    let stylesheets = vec![stylesheet(
        "#missing, div { color: red; } .target { color: blue; }",
    )];
    let dom = document_element("div", vec![("class", Some("target"))], Vec::new());

    let resolved = resolve_document_styles(&dom, matching_environment(), &stylesheets)
        .expect("resolved document style");
    let color = resolved.entries()[0]
        .style()
        .get(CascadePropertyId::Color)
        .and_then(|entry| entry.winner())
        .expect("color winner");

    assert_eq!(color.value.to_css_text().as_deref(), Some("blue"));
    assert_eq!(
        color.priority.specificity(),
        Some(crate::Specificity::new(0, 1, 0))
    );

    let snapshot =
        crate::resolve_document_styles_debug_snapshot(&dom, matching_environment(), &stylesheets)
            .expect("document style debug snapshot");
    assert!(
        snapshot.contains(
            "rule-input[0]: source=stylesheet[2/0] origin=author attachment=style-rule specificity=selector(0,0,1)"
        ),
        "the unmatched #missing selector must not raise the first rule's effective specificity:\n{snapshot}"
    );
    assert!(
        snapshot.contains(
            "rule-input[1]: source=stylesheet[2/1] origin=author attachment=style-rule specificity=selector(0,1,0)"
        ),
        "the .target rule must carry class specificity:\n{snapshot}"
    );
    assert!(
        snapshot.contains(
            "color: winner(source=stylesheet[2/1]/declaration[0], band=author-normal, attachment=style-rule, specificity=selector(0,1,0)"
        ),
        "the class selector must win through cascade priority:\n{snapshot}"
    );
}

#[test]
fn tree_structural_pseudo_enters_the_normal_cascade_with_b_specificity() {
    let sheet = stylesheet("p { color: red; } p:empty { color: blue; }");
    let parsed = html::parse_document(
        "<!doctype html><html><body><p></p><p>content</p></body></html>",
        html::HtmlParseOptions::default(),
    )
    .expect("document parses");
    let resolved = resolve_document_styles(&parsed.document, matching_environment(), &[sheet])
        .expect("resolved document style");
    let paragraphs = resolved
        .entries()
        .iter()
        .filter(|entry| entry.element_name() == "p")
        .collect::<Vec<_>>();

    let empty_winner = paragraphs[0]
        .style()
        .get(CascadePropertyId::Color)
        .and_then(|entry| entry.winner())
        .expect("empty paragraph color winner");
    assert_eq!(empty_winner.value.to_css_text().as_deref(), Some("blue"));
    assert_eq!(
        empty_winner.priority.specificity(),
        Some(crate::Specificity::new(0, 1, 1))
    );

    let non_empty_winner = paragraphs[1]
        .style()
        .get(CascadePropertyId::Color)
        .and_then(|entry| entry.winner())
        .expect("non-empty paragraph color winner");
    assert_eq!(non_empty_winner.value.to_css_text().as_deref(), Some("red"));
    assert_eq!(
        non_empty_winner.priority.specificity(),
        Some(crate::Specificity::C)
    );
}

#[test]
fn resolve_document_styles_threads_parent_style_for_inheritance() {
    let stylesheets = vec![stylesheet("section { color: red; }")];
    let dom = document_element(
        "section",
        Vec::new(),
        vec![element("span", Vec::new(), Vec::new())],
    );

    let resolved = resolve_document_styles(&dom, matching_environment(), &stylesheets)
        .expect("resolved document style");

    assert_eq!(
        resolved.entries()[0]
            .style()
            .get(CascadePropertyId::Color)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("red")
    );
    assert_eq!(
        resolved.entries()[1]
            .style()
            .get(CascadePropertyId::Color)
            .expect("child color")
            .source(),
        &ResolvedValueSource::Inherited
    );
    assert_eq!(
        resolved.entries()[1]
            .style()
            .get(CascadePropertyId::BackgroundColor)
            .expect("child background")
            .source(),
        &ResolvedValueSource::Initial(crate::InitialStyleValue::TransparentColor)
    );
}

#[test]
fn resolve_document_styles_integrates_inline_style_as_structured_author_output() {
    let stylesheets = vec![stylesheet(".hero { color: red; width: 10px; }")];
    let dom = document_element(
        "div",
        vec![
            ("class", Some("hero")),
            ("style", Some("color: blue; width: 20px;")),
        ],
        Vec::new(),
    );

    let resolved = resolve_document_styles(&dom, matching_environment(), &stylesheets)
        .expect("resolved document style");
    let style = resolved.entries()[0].style();

    assert_eq!(
        style
            .get(CascadePropertyId::Color)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("blue")
    );
    assert_eq!(
        style
            .get(CascadePropertyId::Width)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("20px")
    );
    let color_winner = style
        .get(CascadePropertyId::Color)
        .and_then(|entry| entry.winner())
        .expect("inline color winner");
    assert_eq!(color_winner.priority.specificity(), None);
    assert_eq!(color_winner.priority.source_order(), None);
}

#[test]
fn resolve_document_styles_rejects_invalid_supported_values_before_winner_resolution() {
    let stylesheets = vec![stylesheet(
        "div { color: red; color: nonsense; display: block; display: masonry; }",
    )];
    let dom = document_element("div", Vec::new(), Vec::new());

    let resolved = resolve_document_styles(&dom, matching_environment(), &stylesheets)
        .expect("resolved document style");
    let style = resolved.entries()[0].style();

    assert_eq!(
        style
            .get(CascadePropertyId::Color)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("red")
    );
    assert_eq!(
        style
            .get(CascadePropertyId::Display)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("block")
    );
}

#[test]
fn resolve_document_styles_recovers_malformed_inline_declaration_list() {
    let stylesheets = Vec::new();
    let dom = document_element(
        "div",
        vec![("style", Some("color red width: 10px; color: blue;"))],
        Vec::new(),
    );

    let resolved = resolve_document_styles(&dom, matching_environment(), &stylesheets)
        .expect("resolved document style");
    let style = resolved.entries()[0].style();

    assert_eq!(
        style
            .get(CascadePropertyId::Width)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("10px")
    );
    assert_eq!(
        style
            .get(CascadePropertyId::Color)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("blue")
    );
}

#[test]
fn resolve_document_styles_rejects_invalid_outline_shorthand_atomically() {
    let stylesheets = vec![stylesheet(
        "div { outline-color: red; outline-style: solid; outline: 1px 2px; }",
    )];
    let dom = document_element("div", Vec::new(), Vec::new());

    let resolved = resolve_document_styles(&dom, matching_environment(), &stylesheets)
        .expect("resolved document style");
    let style = resolved.entries()[0].style();

    assert_eq!(
        style
            .get(CascadePropertyId::OutlineColor)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("red")
    );
    assert_eq!(
        style
            .get(CascadePropertyId::OutlineStyle)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("solid")
    );
    assert_eq!(
        style
            .get(CascadePropertyId::OutlineWidth)
            .expect("outline-width")
            .source(),
        &ResolvedValueSource::Initial(crate::InitialStyleValue::ZeroPx),
        "invalid shorthand must not partially emit an outline-width candidate"
    );
}

#[test]
fn unsupported_css_wide_longhands_are_not_af7_candidates() {
    let stylesheets = vec![stylesheet(concat!(
        "div { color: red; color: revert; ",
        "width: 40px; width: revert-layer; }",
    ))];
    let dom = document_element("div", Vec::new(), Vec::new());

    let resolved = resolve_document_styles(&dom, matching_environment(), &stylesheets)
        .expect("unsupported declarations remain non-candidates");
    let style = resolved.entries()[0].style();

    assert_eq!(
        style
            .get(CascadePropertyId::Color)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("red")
    );
    assert_eq!(
        style
            .get(CascadePropertyId::Width)
            .and_then(|entry| entry.winner())
            .and_then(|winner| winner.value.to_css_text())
            .as_deref(),
        Some("40px")
    );
}

#[test]
fn unsupported_css_wide_outline_shorthands_are_rejected_atomically() {
    for keyword in ["revert", "revert-layer"] {
        let css = format!("div {{ outline: 2px solid red; outline: {keyword}; }}");
        let resolved = resolve_document_styles(
            &document_element("div", Vec::new(), Vec::new()),
            matching_environment(),
            &[stylesheet(&css)],
        )
        .expect("unsupported shorthand remains a non-candidate");
        let style = resolved.entries()[0].style();

        for (property, expected) in [
            (CascadePropertyId::OutlineColor, "red"),
            (CascadePropertyId::OutlineStyle, "solid"),
            (CascadePropertyId::OutlineWidth, "2px"),
        ] {
            assert_eq!(
                style
                    .get(property)
                    .and_then(|entry| entry.winner())
                    .and_then(|winner| winner.value.to_css_text())
                    .as_deref(),
                Some(expected),
                "{property:?} after outline: {keyword}"
            );
        }
    }
}

#[test]
fn supported_css_wide_outline_shorthand_flows_through_longhand_af7_resolution() {
    let stylesheets = vec![stylesheet(concat!(
        "section { outline: 2px solid red; }",
        "div { outline: inherit; }",
    ))];
    let dom = document_element(
        "section",
        Vec::new(),
        vec![element("div", Vec::new(), Vec::new())],
    );

    let resolved = resolve_document_styles(&dom, matching_environment(), &stylesheets)
        .expect("CSS-wide shorthand resolves through longhands");
    let child = resolved.entries()[1].style();
    let mut shorthand_source = None;

    for property in [
        CascadePropertyId::OutlineColor,
        CascadePropertyId::OutlineStyle,
        CascadePropertyId::OutlineWidth,
    ] {
        let ResolvedValueSource::CssWideKeyword(CssWideResolvedSource::Inherited {
            keyword,
            winner,
        }) = child.get(property).expect("outline longhand").source()
        else {
            panic!("{property:?} must resolve through explicit inherit");
        };
        assert_eq!(*keyword, crate::CssWideKeyword::Inherit);
        assert_eq!(winner.value.to_css_text().as_deref(), Some("inherit"));
        match &shorthand_source {
            Some(source) => assert_eq!(&winner.source, source),
            None => shorthand_source = Some(winner.source),
        }
    }
}

#[test]
fn shorthand_and_longhand_candidates_follow_authored_order_and_importance() {
    let cases = [
        (
            "div { outline: red solid 1px; outline-color: blue; }",
            "blue",
        ),
        (
            "div { outline-color: blue; outline: red solid 1px; }",
            "red",
        ),
        (
            "div { outline: red solid 1px !important; outline-color: blue; }",
            "red",
        ),
        (
            "div { outline-color: blue !important; outline: red solid 1px; }",
            "blue",
        ),
    ];
    for (css, expected) in cases {
        let resolved = resolve_document_styles(
            &document_element("div", Vec::new(), Vec::new()),
            matching_environment(),
            &[stylesheet(css)],
        )
        .expect("shorthand/longhand cascade resolves");
        assert_eq!(
            resolved.entries()[0]
                .style()
                .get(CascadePropertyId::OutlineColor)
                .and_then(|entry| entry.winner())
                .and_then(|winner| winner.value.to_css_text())
                .as_deref(),
            Some(expected),
            "unexpected winner for {css}"
        );
    }
}

#[test]
fn resolve_document_styles_keeps_border_shorthand_unsupported() {
    let stylesheets = vec![stylesheet("div { border: 1px solid red; }")];
    let dom = document_element("div", Vec::new(), Vec::new());

    let resolved = resolve_document_styles(&dom, matching_environment(), &stylesheets)
        .expect("resolved document style");
    let style = resolved.entries()[0].style();

    assert_eq!(
        style
            .get(CascadePropertyId::BorderTopColor)
            .expect("border-top-color")
            .source(),
        &ResolvedValueSource::Initial(crate::InitialStyleValue::TransparentColor)
    );
    assert_eq!(
        style
            .get(CascadePropertyId::BorderTopStyle)
            .expect("border-top-style")
            .source(),
        &ResolvedValueSource::Initial(crate::InitialStyleValue::BorderStyleNone)
    );
    assert_eq!(
        style
            .get(CascadePropertyId::BorderTopWidth)
            .expect("border-top-width")
            .source(),
        &ResolvedValueSource::Initial(crate::InitialStyleValue::ZeroPx)
    );
}

#[test]
fn resolve_document_styles_falls_back_after_invalid_supported_values() {
    let stylesheets = vec![stylesheet(concat!(
        "section { color: red; }",
        "span { color: nonsense; width: -1px; padding-left: -2px; }",
    ))];
    let dom = document_element(
        "section",
        Vec::new(),
        vec![element("span", Vec::new(), Vec::new())],
    );

    let resolved = resolve_document_styles(&dom, matching_environment(), &stylesheets)
        .expect("resolved document style");
    let child_style = resolved.entries()[1].style();

    assert_eq!(
        child_style
            .get(CascadePropertyId::Color)
            .expect("child color")
            .source(),
        &ResolvedValueSource::Inherited
    );
    assert_eq!(
        child_style
            .get(CascadePropertyId::Width)
            .expect("child width")
            .source(),
        &ResolvedValueSource::Initial(crate::InitialStyleValue::AutoKeyword)
    );
    assert_eq!(
        child_style
            .get(CascadePropertyId::PaddingLeft)
            .expect("child padding-left")
            .source(),
        &ResolvedValueSource::Initial(crate::InitialStyleValue::ZeroPx)
    );
}

#[test]
fn try_resolve_document_styles_reports_style_pass_limits() {
    let stylesheets = vec![stylesheet("div { color: red; }")];
    let dom = document_element("div", Vec::new(), Vec::new());
    let limits = StyleResolutionLimits {
        max_top_level_rules_per_document: 0,
        ..StyleResolutionLimits::default()
    };

    let error = try_resolve_document_styles_with_limits(
        &dom,
        matching_environment(),
        &stylesheets,
        &limits,
    )
    .expect_err("style rule limit must fail deterministically");

    assert_eq!(
        error,
        StyleResolutionError::RuleCollectionBuild(crate::RuleCollectionBuildError::LimitExceeded {
            limit: StyleResolutionLimit::TopLevelRulesPerDocument,
            configured: 0,
            observed: 1,
        },)
    );
    assert_eq!(
        error.to_string(),
        "rule collection observed 1 entries above top-level-rules-per-document limit 0"
    );
}

#[test]
fn try_resolve_document_styles_reports_styled_element_limits_before_work() {
    let dom = document_element("main", Vec::new(), Vec::new());
    let limits = StyleResolutionLimits {
        max_styled_elements_per_document: 0,
        ..StyleResolutionLimits::default()
    };

    let error = try_resolve_document_styles_with_limits(&dom, matching_environment(), &[], &limits)
        .expect_err("styled element limit must fail deterministically");

    assert_eq!(
        error,
        StyleResolutionError::LimitExceeded {
            limit: StyleResolutionLimit::StyledElementsPerDocument,
            configured: 0,
        }
    );
    assert!(
        SelectorDomIndex::try_from_document(&dom).is_ok(),
        "a caller's lower style budget must not invalidate the selector projection"
    );
}

#[test]
fn selector_dom_build_failure_propagates_through_cascade_and_debug_apis() {
    let invalid = document(element(
        "html",
        Vec::new(),
        vec![document(element("span", Vec::new(), Vec::new()))],
    ));
    let expected =
        StyleResolutionError::SelectorDomBuild(SelectorDomBuildError::NestedDocument { depth: 2 });

    assert_eq!(
        resolve_document_styles(&invalid, matching_environment(), &[])
            .expect_err("cascade must propagate selector projection failure"),
        expected
    );
    assert_eq!(
        resolve_document_styles_from_cascade_inputs(&invalid, matching_environment(), &[])
            .expect_err("cascade-input path must propagate selector projection failure"),
        expected
    );
    assert_eq!(
        resolve_document_styles_debug_snapshot(&invalid, matching_environment(), &[])
            .expect_err("debug API must propagate selector projection failure"),
        expected
    );
}

#[test]
fn incremental_resolution_does_not_convert_selector_dom_build_failure_to_unavailable() {
    let valid = document_element("html", Vec::new(), Vec::new());
    let previous = resolve_document_styles(&valid, matching_environment(), &[])
        .expect("valid previous style result");
    let invalid = document(element(
        "html",
        Vec::new(),
        vec![document(element("span", Vec::new(), Vec::new()))],
    ));

    let error = try_resolve_document_styles_incremental_suffix_with_limits(
        &invalid,
        matching_environment(),
        &[],
        &previous,
        &[],
        &StyleResolutionLimits::default(),
    )
    .expect_err("build failure must precede the ordinary incremental-unavailable fallback");

    assert_eq!(
        error,
        StyleResolutionError::SelectorDomBuild(SelectorDomBuildError::NestedDocument { depth: 2 })
    );
}

#[test]
fn try_resolve_document_styles_reports_inline_style_byte_limits_before_parsing() {
    let dom = document_element(
        "div",
        vec![("style", Some("color: red; width: 10px;"))],
        Vec::new(),
    );
    let limits = StyleResolutionLimits {
        max_inline_style_bytes: 4,
        ..StyleResolutionLimits::default()
    };

    let error = try_resolve_document_styles_with_limits(&dom, matching_environment(), &[], &limits)
        .expect_err("inline style byte limit must fail before inline parsing");

    assert_eq!(
        error,
        StyleResolutionError::LimitExceeded {
            limit: StyleResolutionLimit::InlineStyleBytes,
            configured: 4,
        }
    );
}

#[test]
fn try_resolve_document_styles_rejects_unrepresentable_limit_configuration() {
    if usize::BITS <= 32 {
        return;
    }

    let dom = document_element("div", Vec::new(), Vec::new());
    let configured = (u32::MAX as usize).saturating_add(1);
    let limits = StyleResolutionLimits {
        max_top_level_rules_per_document: configured,
        ..StyleResolutionLimits::default()
    };

    let error = try_resolve_document_styles_with_limits(&dom, matching_environment(), &[], &limits)
        .expect_err("unrepresentable style-pass configuration must be rejected explicitly");

    assert_eq!(
        error,
        StyleResolutionError::UnsupportedConfiguration {
            limit: StyleResolutionLimit::TopLevelRulesPerDocument,
            configured,
            max_supported: u32::MAX as usize,
        }
    );
}

#[test]
fn cascade_budget_failure_propagates_through_full_and_incremental_resolution() {
    let dom = document_element("div", Vec::new(), Vec::new());
    let limits = StyleResolutionLimits {
        max_declaration_inputs_per_element: usize::MAX,
        max_inline_declarations_per_element: 1,
        ..StyleResolutionLimits::default()
    };
    let expected =
        StyleResolutionError::CascadeResolution(CascadeResolutionError::CandidateCeilingOverflow {
            stylesheet_limit: usize::MAX,
            inline_limit: 1,
        });
    assert_eq!(
        try_resolve_document_styles_with_limits(&dom, matching_environment(), &[], &limits)
            .expect_err("full resolution must propagate cascade budget failure"),
        expected
    );

    let previous = resolve_document_styles(&dom, matching_environment(), &[])
        .expect("default-budget previous style resolves");
    assert_eq!(
        try_resolve_document_styles_incremental_suffix_with_limits(
            &dom,
            matching_environment(),
            &[],
            &previous,
            &[],
            &limits,
        )
        .expect_err("cascade failure must not become incremental unavailability"),
        expected
    );
}

struct ImageHints(crate::cascade::ImageDimensions);

impl crate::cascade::ImageDimensionProvider for ImageHints {
    fn dimensions(&self, owner: html::internal::Id) -> crate::cascade::ImageDimensions {
        if owner == html::internal::Id(51) {
            self.0
        } else {
            Default::default()
        }
    }
}

fn hinted_document(style: &str) -> html::Node {
    document_element(
        "div",
        vec![],
        vec![
            html::internal::node_element_from_parts(
                html::internal::Id(51),
                html::internal::html_name("img"),
                vec![html::internal::unqualified_attribute("style", style)],
                vec![],
                vec![],
            ),
            html::internal::node_element_from_parts(
                html::internal::Id(73),
                html::internal::html_name("span"),
                vec![],
                vec![],
                vec![],
            ),
            html::internal::node_element_from_parts(
                html::internal::Id(74),
                html::internal::html_name("span"),
                vec![],
                vec![],
                vec![],
            ),
        ],
    )
}

#[test]
fn ak7_hints_follow_materialized_owners_and_reject_stale_prefixes() {
    use crate::{RuleCollection, StyleResolutionExecution, cascade::ImageDimensions};
    let dom = hinted_document("width: invalid; height: auto");
    let limits = StyleResolutionLimits::default();
    let collection = RuleCollection::try_new(&[], &limits).unwrap();
    let hints = ImageHints(ImageDimensions {
        width: Some(21),
        height: Some(7),
    });
    let pass =
        StyleResolutionExecution::try_new(&dom, matching_environment(), &collection, &limits)
            .unwrap()
            .with_image_hints(&hints);
    let initial = pass.resolve_document_styles().unwrap();
    let snapshot = initial.to_debug_snapshot();
    assert!(snapshot.starts_with("version: 4\nresolved-document-style"));
    let assert_image = |resolved: &crate::ResolvedDocumentStyle, width, ratio| {
        let image = resolved.entries()[1].style();
        assert_eq!(
            image.get(CascadePropertyId::Width).unwrap().source(),
            &ResolvedValueSource::ImageDimensionHint(width)
        );
        let height = image.get(CascadePropertyId::Height).unwrap();
        assert!(matches!(
            height.winner().unwrap().source,
            crate::CascadeDeclarationSource::InlineStyle(_)
        ));
        let computed = crate::compute_document_styles_from_resolved_styles(&dom, resolved).unwrap();
        let style = computed.entries()[1].style();
        assert_eq!(
            style.width(),
            Some(crate::LengthPercentage::Length(crate::Length::Px(
                width as f32
            )))
        );
        assert_eq!(style.height(), None);
        assert_eq!(style.image_hint_axes(), [true, false]);
        assert_eq!(style.image_ratio(), ratio);
    };
    assert_image(&initial, 21, Some([21, 7]));
    for (id, prefix) in [(51, 1), (73, 2)] {
        let suffix = pass
            .resolve_document_styles_incremental_suffix(&initial, &[html::internal::Id(id)])
            .unwrap()
            .unwrap();
        assert_eq!(suffix.stats.reused_prefix_len, prefix);
        assert_eq!(
            suffix.stats.recomputed_len,
            initial.entries().len() - prefix
        );
        // Reparsed inline declarations have fresh source-buffer identities.
        assert_eq!(suffix.resolved.to_debug_snapshot(), snapshot);
        assert_image(&suffix.resolved, 21, Some([21, 7]));
    }
    let changed = ImageHints(ImageDimensions {
        width: Some(10),
        height: None,
    });
    let pass = pass.with_image_hints(&changed);
    assert!(
        pass.resolve_document_styles_incremental_suffix(&initial, &[html::internal::Id(73)])
            .unwrap()
            .is_none()
    );
    let full = pass.resolve_document_styles().unwrap();
    assert_ne!(snapshot, full.to_debug_snapshot());
    assert_image(&full, 10, None);
    assert_eq!(full.entries()[1].style().image_dimensions, changed.0);
    assert_eq!(
        full.entries()[2].style().image_dimensions,
        ImageDimensions::default()
    );
}

#[test]
fn ak7_ratio_only_change_invalidates_layout_and_preserves_ordinary_reuse() {
    use crate::{
        ComputedStyleInvalidationImpact, RuleCollection, StyleResolutionExecution,
        cascade::ImageDimensions,
    };
    let dom = hinted_document("width:auto; height:auto");
    let limits = StyleResolutionLimits::default();
    let collection = RuleCollection::try_new(&[], &limits).unwrap();
    let compute = |w| {
        let hints = ImageHints(ImageDimensions {
            width: Some(w),
            height: Some(10),
        });
        let resolved =
            StyleResolutionExecution::try_new(&dom, matching_environment(), &collection, &limits)
                .unwrap()
                .with_image_hints(&hints)
                .resolve_document_styles()
                .unwrap();
        let computed =
            crate::compute_document_styles_from_resolved_styles_with_reuse_stats(&dom, &resolved)
                .unwrap();
        assert!(computed.reuse_stats.hits > 0);
        let image = computed.computed.entries()[1].style().clone();
        assert_eq!(image.width(), None);
        assert_eq!(image.height(), None);
        assert_eq!(image.image_hint_axes(), [false, false]);
        assert_eq!(image.image_ratio(), Some([w, 10]));
        assert_eq!(computed.computed.entries()[2].style().image_ratio(), None);
        assert_eq!(
            image
                .with_property(
                    CascadePropertyId::Width,
                    crate::ComputedValue::LengthPercentageOrAuto(None)
                )
                .unwrap()
                .image_ratio(),
            image.image_ratio()
        );
        image
    };
    assert_eq!(
        compute(30).invalidation_impact_against(&compute(20)),
        ComputedStyleInvalidationImpact::LayoutAffecting
    );
}

#[test]
fn ak7_hints_do_not_bypass_the_inline_declaration_budget() {
    use crate::{RuleCollection, StyleResolutionExecution, cascade::ImageDimensions};
    let dom = hinted_document("width: auto; height: auto");
    let hints = ImageHints(ImageDimensions {
        width: Some(12),
        height: Some(6),
    });
    let previous = resolve_document_styles(&dom, matching_environment(), &[]).unwrap();
    let limits = StyleResolutionLimits {
        max_inline_declarations_per_element: 1,
        ..Default::default()
    };
    let collection = RuleCollection::try_new(&[], &limits).unwrap();
    let execution =
        StyleResolutionExecution::try_new(&dom, matching_environment(), &collection, &limits)
            .unwrap()
            .with_image_hints(&hints);
    let failure = execution
        .resolve_document_styles()
        .expect_err("two authored declarations exceed the limit");
    assert_eq!(
        execution
            .resolve_document_styles_incremental_suffix(&previous, &[html::internal::Id(51)])
            .unwrap_err(),
        failure
    );
}

#[test]
fn ak9_video_hints_and_no_ui_audio_survive_style_reuse_and_suffix_resolution() {
    use crate::{Display, RuleCollection, StyleResolutionExecution, cascade::ImageDimensions};
    use html::{
        ElementNamespace::{Html, Svg},
        internal::{Id, expanded_name, node_element_from_parts, unqualified_attribute},
    };
    for (namespace, eligible) in [(Html, true), (Svg, false)] {
        let child = |id, name, style: &str| {
            node_element_from_parts(
                Id(id),
                expanded_name(namespace, name),
                if style.is_empty() {
                    vec![]
                } else {
                    vec![unqualified_attribute("style", style)]
                },
                vec![],
                vec![],
            )
        };
        let dom = document_element(
            "div",
            vec![],
            vec![
                child(51, "video", "width:auto;height:invalid"),
                child(52, "span", ""),
                child(53, "audio", ""),
                child(54, "span", ""),
                child(55, "audio", "display:block!important"),
                child(56, "video", "width:0;height:initial"),
            ],
        );
        let limits = StyleResolutionLimits::default();
        let collection = RuleCollection::try_new(&[], &limits).unwrap();
        let hints = ImageHints(ImageDimensions {
            width: Some(40),
            height: Some(20),
        });
        let pass =
            StyleResolutionExecution::try_new(&dom, matching_environment(), &collection, &limits)
                .unwrap()
                .with_image_hints(&hints);
        let full = pass.resolve_document_styles().unwrap();
        let suffix = pass
            .resolve_document_styles_incremental_suffix(&full, &[Id(54)])
            .unwrap()
            .unwrap();
        for resolved in [&full, &suffix.resolved] {
            let result = crate::compute_document_styles_from_resolved_styles_with_reuse_stats(
                &dom, resolved,
            )
            .unwrap();
            assert!(result.reuse_stats.hits > 0);
            let entries = result.computed.entries();
            let video = entries[1].style();
            assert_eq!(video.width(), None);
            assert_eq!(video.image_hint_axes(), [false, eligible]);
            assert_eq!(video.image_ratio(), eligible.then_some([40, 20]));
            assert_eq!(entries[2].style().display(), Display::Inline);
            assert_eq!(
                entries[3].style().display(),
                if eligible {
                    Display::None
                } else {
                    Display::Inline
                }
            );
            assert_eq!(entries[4].style().display(), Display::Inline);
            assert_eq!(
                entries[5].style().display(),
                if eligible {
                    Display::None
                } else {
                    Display::Block
                }
            );
            assert!(
                resolved.entries()[5]
                    .style()
                    .get(CascadePropertyId::Display)
                    .unwrap()
                    .winner()
                    .is_some()
            );
            assert_eq!(entries[6].style().image_hint_axes(), [false, false]);
        }
    }
}
