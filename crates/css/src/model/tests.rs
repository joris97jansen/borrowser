use super::{
    AtRuleBlock, PageBlockItemKind, PageDeclarationValue, PageIgnoredReason, PageOrientation,
    PagePaper, PageRule, PageRuleReason, PageSide, PageSize, PropertyNameKind, Rule, Stylesheet,
    StylesheetParseCompletion, ValueComponent, ValueToken, parse_stylesheet,
    parse_stylesheet_with_options, serialize_declaration_for_snapshot, serialize_rule_for_snapshot,
    serialize_value_for_snapshot,
};
use crate::media::{MediaAxis, MediaComparison, MediaExpr, MediaFeature, MediaType};
use crate::selectors::SelectorListParseResult;
use crate::syntax::{
    CssBlockKind, CssNumericKind, DiagnosticKind, DiagnosticSeverity, ParseOptions,
};

fn aq8_page_rule(sheet: &Stylesheet, index: usize) -> &PageRule {
    let Rule::At(rule) = &sheet.rules[index] else {
        panic!("expected page at-rule");
    };
    rule.page.as_deref().expect("expected typed page result")
}

#[test]
fn aq8_unqualified_sizes_and_absolute_margin_values() {
    use crate::values::CssNumberScalar;
    use PageDeclarationValue::{Margin, Margins, Size};
    use PageOrientation::{Landscape, Portrait};

    let px = |value| CssNumberScalar::new(value).unwrap();
    let parse = parse_stylesheet_with_options(
        r"@\50 AGE /* trivia */ {
            size:auto; size:portrait; size:LANDSCAPE; size:a4; size:Letter;
            size:A4 landscape; size:portrait LETTER; size:0 12p\78; size:10PX;
            margin:0; margin:1px -2px; margin:3px 4px 5px; margin:6px 7px 8px 9px;
            m\61 rgin-top:1in; margin-right:2.54CM; margin-bottom:25.4mm; margin-left:101.6Q;
            margin-left:72pt; margin-top:6pc;
        }",
        &ParseOptions::stylesheet(),
    );
    assert_eq!(parse.completion(), StylesheetParseCompletion::Complete);
    let PageRule::Parsed(items) = aq8_page_rule(&parse.stylesheet, 0) else {
        panic!("expected parsed page declarations");
    };
    let values: Vec<_> = items
        .iter()
        .map(|item| match &item.kind {
            PageBlockItemKind::Declaration {
                value,
                important: None,
            } => *value,
            other => panic!("unexpected page item: {other:?}"),
        })
        .collect();
    assert_eq!(
        &values[..13],
        &[
            Size(PageSize::Auto),
            Size(PageSize::Orientation(Portrait)),
            Size(PageSize::Orientation(Landscape)),
            Size(PageSize::Paper {
                paper: PagePaper::A4,
                orientation: None
            }),
            Size(PageSize::Paper {
                paper: PagePaper::Letter,
                orientation: None
            }),
            Size(PageSize::Paper {
                paper: PagePaper::A4,
                orientation: Some(Landscape)
            }),
            Size(PageSize::Paper {
                paper: PagePaper::Letter,
                orientation: Some(Portrait)
            }),
            Size(PageSize::Absolute {
                width: px(0.0),
                height: px(12.0)
            }),
            Size(PageSize::Absolute {
                width: px(10.0),
                height: px(10.0)
            }),
            Margins([px(0.0); 4]),
            Margins([px(1.0), px(-2.0), px(1.0), px(-2.0)]),
            Margins([px(3.0), px(4.0), px(5.0), px(4.0)]),
            Margins([px(6.0), px(7.0), px(8.0), px(9.0)]),
        ]
    );
    for (value, side) in values[13..].iter().zip([
        PageSide::Top,
        PageSide::Right,
        PageSide::Bottom,
        PageSide::Left,
        PageSide::Left,
        PageSide::Top,
    ]) {
        let Margin(actual_side, value) = *value else {
            panic!("expected margin longhand");
        };
        assert_eq!(actual_side, side);
        assert!((value.get() - 96.0).abs() < 1e-10);
    }
    assert_eq!(values.len(), 19);
    let snapshot = parse.to_debug_snapshot();
    assert_eq!(snapshot, parse.to_debug_snapshot());
    assert!(snapshot.contains("page: parsed"));
    assert!(snapshot.contains("size: 0px 12px"));
    assert!(snapshot.contains("margin: 6px 7px 8px 9px"));
}

#[test]
fn aq8_page_priority_decodes_escapes_without_changing_element_priority() {
    let parse = parse_stylesheet_with_options(
        r"@page {
            margin:1px !important; margin:2px ! /**/ ImPoRtAnT;
            margin:3px !\69mportant; margin:4px !\69mportants;
            margin:5px !\69mportant extra; margin:6px;
        }
        p {margin-left:3px !\69mportant; margin-right:2px !ImPoRtAnT}",
        &ParseOptions::stylesheet(),
    );
    let PageRule::Parsed(items) = aq8_page_rule(&parse.stylesheet, 0) else {
        panic!("expected parsed page declarations");
    };
    assert_eq!(items.len(), 6);
    for (index, suffix) in ["!important", "! /**/ ImPoRtAnT", r"!\69mportant"]
        .into_iter()
        .enumerate()
    {
        let PageBlockItemKind::Declaration {
            value: PageDeclarationValue::Margins(sides),
            important: Some(annotation),
        } = &items[index].kind
        else {
            panic!("expected page margin with priority");
        };
        assert_eq!(parse.input.slice(annotation.span), Some(suffix));
        assert_eq!(sides.map(|side| side.get()), [(index + 1) as f64; 4]);
    }
    for item in &items[3..5] {
        assert_eq!(
            item.kind,
            PageBlockItemKind::Ignored(PageIgnoredReason::UnsupportedValue)
        );
    }
    assert!(matches!(
        items[5].kind,
        PageBlockItemKind::Declaration {
            important: None,
            ..
        }
    ));
    let Rule::Style(element) = &parse.stylesheet.rules[1] else {
        panic!("expected adjacent ordinary style rule");
    };
    assert!(element.declarations.declarations[0].important.is_none());
    assert!(declaration_value_contains_important(
        &element.declarations.declarations[0].value.components
    ));
    assert!(element.declarations.declarations[1].important.is_some());
    assert!(
        parse
            .to_debug_snapshot()
            .contains("margin: 3px 3px 3px 3px important @")
    );
}

#[test]
fn aq8_deferred_selectors_and_nested_margin_box_recovery() {
    let parse = parse_stylesheet_with_options(
        "@page named {size:a4} @page :first {size:a4} @page :left {margin:1px}
         @page :right {margin:2px} @page named:first, :left {margin:3px}
         @page; @media print {@page {size:a4} p{color:red}}
         @page {size:letter; @top-left {content:'a;b'; margin:90px}
                margin-left:2px; @other x {size:a4}
                margin:1px calc(2px); broken; size:120px 300px;}
         p{color:blue}
         @page {margin:1px",
        &ParseOptions::stylesheet(),
    );
    for index in 0..5 {
        assert_eq!(
            aq8_page_rule(&parse.stylesheet, index),
            &PageRule::Deferred(PageRuleReason::UnsupportedSelector),
        );
    }
    assert_eq!(
        aq8_page_rule(&parse.stylesheet, 5),
        &PageRule::Deferred(PageRuleReason::MissingBlock)
    );
    let Rule::At(group) = &parse.stylesheet.rules[6] else {
        panic!("expected media group");
    };
    let Rule::At(nested) = &group.children[0].rule else {
        panic!("expected nested page");
    };
    assert_eq!(
        nested.page.as_deref(),
        Some(&PageRule::Deferred(PageRuleReason::ConditionalPlacement))
    );
    let PageRule::Parsed(items) = aq8_page_rule(&parse.stylesheet, 7) else {
        panic!("expected parsed page declarations");
    };
    assert_eq!(items.len(), 7);
    for (index, reason) in [
        (1, PageIgnoredReason::UnsupportedMarginBox),
        (3, PageIgnoredReason::UnsupportedNestedAtRule),
        (4, PageIgnoredReason::UnsupportedValue),
        (5, PageIgnoredReason::MalformedDeclaration),
    ] {
        assert_eq!(items[index].kind, PageBlockItemKind::Ignored(reason));
    }
    assert!(matches!(
        items[2].kind,
        PageBlockItemKind::Declaration {
            value: PageDeclarationValue::Margin(PageSide::Left, _),
            ..
        }
    ));
    assert!(matches!(parse.stylesheet.rules[8], Rule::Style(_)));
    assert_eq!(
        aq8_page_rule(&parse.stylesheet, 9),
        &PageRule::Deferred(PageRuleReason::UnclosedBlock)
    );
    let snapshot = parse.to_debug_snapshot();
    assert!(snapshot.contains("page: deferred conditional-placement"));
    assert!(snapshot.contains("ignored unsupported-margin-box"));
    assert!(snapshot.contains("size: 120px 300px"));
}

#[test]
fn aq8_page_length_failures_never_keep_partial_values() {
    let sheet = parse_stylesheet(
        "@page {size:-1px; size:2; size:50%; size:1e308in; size:1e309px;
                size:1e-9999px; size:-1e-9999px; size:1px 2px 3px;
                size:auto landscape; size:a4 letter; size:letter 1in;
                margin:auto; margin:1vw; margin:1px 2%; margin:0 0 0 0 0;
                margin-top:1px 2px; margin-left:-0;}",
    );
    let PageRule::Parsed(items) = aq8_page_rule(&sheet, 0) else {
        panic!("expected parsed page");
    };
    let (last, rejected) = items.split_last().unwrap();
    assert_eq!(rejected.len(), 16);
    assert!(
        rejected.iter().all(
            |item| item.kind == PageBlockItemKind::Ignored(PageIgnoredReason::UnsupportedValue)
        )
    );
    let PageBlockItemKind::Declaration {
        value: PageDeclarationValue::Margin(PageSide::Left, value),
        ..
    } = last.kind
    else {
        panic!("expected signed zero to be valid");
    };
    assert_eq!(value.get().to_bits(), 0);
}

#[test]
fn aq8_page_recovery_preserves_following_declarations() {
    use PageIgnoredReason::*;

    for (body, ignored, reason, following) in [
        (
            "broken margin:2px; size:A4;",
            "broken margin:2px",
            MalformedDeclaration,
            Some("size:A4"),
        ),
        (
            "broken; margin:2px;",
            "broken",
            MalformedDeclaration,
            Some("margin:2px"),
        ),
        (
            ".bogus { margin:90px } margin:2px;",
            ".bogus { margin:90px }",
            MalformedDeclaration,
            Some("margin:2px"),
        ),
        (
            "@top-left { margin:90px } margin:2px;",
            "@top-left { margin:90px }",
            UnsupportedMarginBox,
            Some("margin:2px"),
        ),
        (
            "--x: {} margin:90px; size:A4;",
            "--x: {} margin:90px",
            UnsupportedProperty,
            Some("size:A4"),
        ),
        (
            "margin:1px size:A4;",
            "margin:1px size:A4",
            UnsupportedValue,
            None,
        ),
        (
            "margin:hover { margin:90px } margin:2px",
            "margin:hover { margin:90px }",
            MalformedDeclaration,
            Some("margin:2px"),
        ),
        (
            r"\2d -x /**/: {} margin:90px; size:A4",
            r"\2d -x /**/: {} margin:90px",
            UnsupportedProperty,
            Some("size:A4"),
        ),
        (
            r"margin: bogus({ margin:90px; }); margin-left:2px !\69mportant",
            "margin: bogus({ margin:90px; })",
            UnsupportedValue,
            Some(r"margin-left:2px !\69mportant"),
        ),
        (
            "@top-left margin:91px; margin:2px",
            "@top-left margin:91px",
            UnsupportedMarginBox,
            Some("margin:2px"),
        ),
        (
            "@top-left margin:91px",
            "@top-left margin:91px",
            UnsupportedMarginBox,
            None,
        ),
        (
            "broken margin:2px",
            "broken margin:2px",
            MalformedDeclaration,
            None,
        ),
    ] {
        let source = format!("p{{color:red}} @page {{{body}}} @media print {{q{{color:blue}}}}");
        let parse = parse_stylesheet_with_options(&source, &ParseOptions::stylesheet());
        assert_eq!(parse.completion(), StylesheetParseCompletion::Complete);
        assert_eq!(parse.stylesheet.rules.len(), 3);
        assert!(matches!(parse.stylesheet.rules[0], Rule::Style(_)));
        let Rule::At(media) = &parse.stylesheet.rules[2] else {
            panic!("expected following media rule: {body}");
        };
        assert!(media.media.is_some());
        assert_eq!(media.children.len(), 1);
        let PageRule::Parsed(items) = aq8_page_rule(&parse.stylesheet, 1) else {
            panic!("expected parsed page: {body}");
        };
        assert_eq!(items.len(), 1 + usize::from(following.is_some()), "{body}");
        assert_eq!(parse.input.slice(items[0].span), Some(ignored));
        assert_eq!(items[0].kind, PageBlockItemKind::Ignored(reason));
        if let Some(authored) = following {
            let item = &items[1];
            assert_eq!(parse.input.slice(item.span), Some(authored));
            let PageBlockItemKind::Declaration { value, important } = &item.kind else {
                panic!("expected surviving declaration: {body}");
            };
            let px = crate::values::CssNumberScalar::new(2.0).unwrap();
            let (expected, priority) = match authored {
                "size:A4" => (
                    PageDeclarationValue::Size(PageSize::Paper {
                        paper: PagePaper::A4,
                        orientation: None,
                    }),
                    None,
                ),
                "margin:2px" => (PageDeclarationValue::Margins([px; 4]), None),
                _ => (
                    PageDeclarationValue::Margin(PageSide::Left, px),
                    Some(r"!\69mportant"),
                ),
            };
            assert_eq!(*value, expected, "{body}");
            assert_eq!(
                important
                    .as_ref()
                    .and_then(|item| parse.input.slice(item.span)),
                priority
            );
        }
    }
}

#[test]
fn aq8_statement_budget_is_local_with_diagnostics_disabled() {
    let mut options = ParseOptions::stylesheet();
    options.collect_diagnostics = false;
    options.limits.max_diagnostics = 0;
    options.limits.max_declarations_per_rule = 2;
    let source = concat!(
        "@page {.x{margin:9px} margin:2px; ;; } ",
        "@page {.x{margin:9px} margin:2px; size:A4;} ",
        "p{color:red} @media print {q{color:blue}}"
    );
    let parse = parse_stylesheet_with_options(source, &options);
    assert_eq!(parse.completion(), StylesheetParseCompletion::Complete);
    assert!(parse.diagnostics.is_empty());
    assert!(
        matches!(aq8_page_rule(&parse.stylesheet, 0), PageRule::Parsed(items)
            if items.len() == 2
                && items[0].kind == PageBlockItemKind::Ignored(PageIgnoredReason::MalformedDeclaration)
                && matches!(items[1].kind, PageBlockItemKind::Declaration { .. }))
    );
    assert_eq!(
        aq8_page_rule(&parse.stylesheet, 1),
        &PageRule::Deferred(PageRuleReason::StatementLimit { limit: 2 })
    );
    let Rule::At(page) = &parse.stylesheet.rules[1] else {
        panic!("expected page");
    };
    let Some(AtRuleBlock::Preserved(block)) = &page.block else {
        panic!("expected intact page syntax");
    };
    assert_eq!(
        parse.input.slice(block.span),
        Some("{.x{margin:9px} margin:2px; size:A4;}")
    );
    assert!(matches!(parse.stylesheet.rules[2], Rule::Style(_)));
    let Rule::At(media) = &parse.stylesheet.rules[3] else {
        panic!("expected neighboring media rule");
    };
    assert!(media.media.is_some());
    assert_eq!(media.children.len(), 1);
    assert!(
        parse
            .to_debug_snapshot()
            .contains("page: deferred statement-limit limit=2")
    );

    // A real stylesheet rule limit still governs the entire source, even
    // though the first page block was intact.
    options.limits.max_rules = 1;
    let incomplete = parse_stylesheet_with_options("@page {margin:2px} p{color:red}", &options);
    assert_eq!(
        incomplete.completion(),
        StylesheetParseCompletion::ResourceLimited
    );
    assert_eq!(
        aq8_page_rule(&incomplete.stylesheet, 0),
        &PageRule::Deferred(PageRuleReason::IncompleteSource)
    );
}

#[test]
fn aq8_later_selector_limit_discards_typed_page_data() {
    let source = "@page { margin: 2px } div, span { color: red }";
    let mut options = ParseOptions::stylesheet();
    options.collect_diagnostics = false;
    options.limits.max_diagnostics = 0;

    let complete = parse_stylesheet_with_options(source, &options);
    assert_eq!(complete.completion(), StylesheetParseCompletion::Complete);
    let PageRule::Parsed(items) = aq8_page_rule(&complete.stylesheet, 0) else {
        panic!("expected a parsed page in the complete stylesheet");
    };
    let margin = crate::values::CssNumberScalar::new(2.0).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].kind,
        PageBlockItemKind::Declaration {
            value: PageDeclarationValue::Margins([margin; 4]),
            important: None,
        }
    );

    // The later selector list hits a model limit after the page body was parsed.
    options.limits.max_selectors_per_rule = 1;
    let limited = parse_stylesheet_with_options(source, &options);
    assert_eq!(
        limited.completion(),
        StylesheetParseCompletion::ResourceLimited
    );
    assert!(limited.diagnostics.is_empty());
    assert_eq!(
        aq8_page_rule(&limited.stylesheet, 0),
        &PageRule::Deferred(PageRuleReason::IncompleteSource)
    );
    let Rule::At(page) = &limited.stylesheet.rules[0] else {
        panic!("expected the preserved page rule");
    };
    let Some(AtRuleBlock::Preserved(block)) = &page.block else {
        panic!("expected the preserved page block");
    };
    assert_eq!(limited.input.slice(block.span), Some("{ margin: 2px }"));
}

#[test]
fn model_stylesheet_preserves_rule_order_and_supported_rule_kinds() {
    let stylesheet = parse_stylesheet(
        "@MEDIA screen { div { color: red; } } div, span { color: blue; } @unknown foo;",
    );

    assert_eq!(stylesheet.rules.len(), 3);

    let Rule::At(first) = &stylesheet.rules[0] else {
        panic!("expected first rule to be an at-rule");
    };
    assert_eq!(first.name.as_deref(), Some("media"));
    assert!(matches!(first.block, Some(AtRuleBlock::Preserved(_))));
    assert!(
        matches!(first.media.as_ref().and_then(|list| list.members.first()),
        Some(member) if member.expr == MediaExpr::Type(MediaType::Screen))
    );

    let Rule::Style(second) = &stylesheet.rules[1] else {
        panic!("expected second rule to be a style rule");
    };
    assert_eq!(second.declarations.declarations.len(), 1);
    let SelectorListParseResult::Parsed(selectors) = &second.selectors else {
        panic!("expected structured selectors on style rule");
    };
    assert_eq!(selectors.len(), 2);
    assert!(selectors.span().is_some());

    let Rule::At(third) = &stylesheet.rules[2] else {
        panic!("expected third rule to be an at-rule");
    };
    assert_eq!(third.name.as_deref(), Some("unknown"));
    assert!(third.block.is_none());
    assert!(third.media.is_none());
}

#[test]
fn media_at_rules_attach_typed_results_without_owning_another_input() {
    let parse = parse_stylesheet_with_options(
        "@media screen and (min-width: 600px) {} @media print {}",
        &ParseOptions::stylesheet(),
    );
    for (index, expected) in [(0, "screen and (min-width: 600px)"), (1, "print")] {
        let Rule::At(rule) = &parse.stylesheet.rules[index] else {
            panic!("at-rule")
        };
        let media = rule.media.as_ref().expect("typed @media result");
        assert_eq!(media.members.len(), 1);
        assert_eq!(parse.input.slice(media.span).map(str::trim), Some(expected));
        assert_eq!(media.span.input_id, parse.input.id());
        assert_eq!(rule.prelude.span, Some(media.span));
        assert_eq!(
            parse
                .input
                .slice(rule.prelude.span.expect("prelude span"))
                .map(str::trim),
            Some(expected)
        );
    }
}

#[test]
fn media_at_rule_model_snapshot_keeps_typed_and_preserved_prelude() {
    let parse = parse_stylesheet_with_options("@media screen {}", &ParseOptions::stylesheet());
    let Rule::At(rule) = &parse.stylesheet.rules[0] else {
        panic!("media at-rule")
    };
    assert_eq!(
        parse.input.slice(rule.prelude.span.expect("prelude")),
        Some(" screen ")
    );
    assert_eq!(
        serialize_rule_for_snapshot(&parse.input, &Rule::At(rule.clone())),
        concat!(
            "rule at(name=\"media\") @0..16\n",
            "  media version: 1\n",
            "  media media-query-list @6..14 incomplete=false\n",
            "  media member[0] @7..13 screen\n",
            "  media diagnostics-emitted: 0\n",
            "  prelude @6..14\n",
            "    - token(whitespace) @6..7\n",
            "    - token(ident(\"screen\")) @7..13\n",
            "    - token(whitespace) @13..14\n",
            "  block(kind=preserved:curly) @14..16\n",
        )
    );
}

#[test]
fn media_at_rule_rejects_bad_lexical_member_and_keeps_comma_neighbor() {
    let mut options = ParseOptions::stylesheet();
    options.limits.max_diagnostics = 0;
    let parse =
        parse_stylesheet_with_options("@media (vendor-feature: \"bad\n), print {}", &options);
    let Rule::At(rule) = &parse.stylesheet.rules[0] else {
        panic!("media at-rule")
    };
    let media = rule.media.as_ref().expect("attached media query list");
    assert_eq!(media.members.len(), 2);
    assert_eq!(media.members[0].expr, MediaExpr::InvalidNotAll);
    assert_eq!(media.members[1].expr, MediaExpr::Type(MediaType::Print));
    assert!(media.diagnostics.is_empty());
    assert!(media.diagnostics_emitted > 0);
}

#[test]
fn media_at_rule_rejects_malformed_members_with_capped_diagnostics() {
    let mut options = ParseOptions::stylesheet();
    options.limits.max_diagnostics = 0;
    for source in [
        "@media (vendor-feature: ]), print {}",
        "@media (height: 2quux), print {}",
        "@media (width: -1quux), print {}",
        "@media (2em < width < 2quux), print {}",
        "@media (resolution: -1quux), print {}",
        "@media (color: 1.5), print {}",
        "@media (orientation: sideways), print {}",
        "@media (aspect-ratio: 16/foo), print {}",
    ] {
        let parse = parse_stylesheet_with_options(source, &options);
        let Rule::At(rule) = &parse.stylesheet.rules[0] else {
            panic!("media at-rule: {source}")
        };
        let media = rule.media.as_ref().expect("attached media query list");
        assert_eq!(media.members.len(), 2, "{source}");
        assert_eq!(media.members[0].expr, MediaExpr::InvalidNotAll);
        assert_eq!(media.members[1].expr, MediaExpr::Type(MediaType::Print));
        assert!(media.diagnostics.is_empty());
        assert!(media.diagnostics_emitted > 0);
    }
}

#[test]
fn media_at_rule_defers_general_enclosed_parentheses_with_capped_diagnostics() {
    let mut options = ParseOptions::stylesheet();
    options.limits.max_diagnostics = 0;
    for condition in [
        "(10px)",
        "(vendor-feature value)",
        "()",
        "(not (10px))",
        "(not (vendor-feature value))",
        "(not ())",
        "not (10px)",
        "screen and (vendor-feature value)",
        "(not foo)",
        "((width) junk)",
        "(width:)",
        "(orientation:)",
        "(aspect-ratio:)",
        "(width >)",
        "(width foo 10px)",
        "(width == 10px)",
        "(600px == width)",
        "(not (width:))",
        "screen and (width:)",
    ] {
        let source = format!("@media {condition}, print {{}}");
        let parse = parse_stylesheet_with_options(&source, &options);
        let Rule::At(rule) = &parse.stylesheet.rules[0] else {
            panic!("media at-rule: {source}")
        };
        let media = rule.media.as_ref().expect("attached media query list");
        assert_eq!(media.members.len(), 2, "{source}");
        assert!(matches!(media.members[0].expr, MediaExpr::Deferred(_)));
        assert_eq!(parse.input.slice(media.members[0].span), Some(condition));
        assert_eq!(media.members[1].expr, MediaExpr::Type(MediaType::Print));
        assert!(media.diagnostics.is_empty());
        assert_eq!(media.diagnostics_emitted, 1);
    }
}

#[test]
fn media_at_rule_defers_valid_unrepresented_numeric_values() {
    let parse = parse_stylesheet_with_options(
        "@media (width: 2em), (color: 4294967296), print {}",
        &ParseOptions::stylesheet(),
    );
    let Rule::At(rule) = &parse.stylesheet.rules[0] else {
        panic!("media at-rule")
    };
    let media = rule.media.as_ref().expect("attached media query list");
    assert_eq!(media.members.len(), 3);
    assert!(matches!(&media.members[0].expr, MediaExpr::Deferred(_)));
    assert!(matches!(&media.members[1].expr, MediaExpr::Deferred(_)));
    assert_eq!(media.members[2].expr, MediaExpr::Type(MediaType::Print));
}

#[test]
fn media_at_rule_defers_negative_range_values_with_capped_diagnostics() {
    let mut options = ParseOptions::stylesheet();
    options.limits.max_diagnostics = 0;
    for condition in [
        "(width: -1px)",
        "(min-width: -1em)",
        "(max-height: -1px)",
        "(width <= -1px)",
        "(-1em < width < 900px)",
        "(resolution: -1dpi)",
        "(color: -1)",
        "not (width: -1px)",
        "(not (resolution: -1dppx))",
    ] {
        let source = format!("@media {condition}, print {{}}");
        let parse = parse_stylesheet_with_options(&source, &options);
        let Rule::At(rule) = &parse.stylesheet.rules[0] else {
            panic!("media at-rule: {source}");
        };
        let media = rule.media.as_ref().expect("attached media query list");
        assert_eq!(media.members.len(), 2, "{source}");
        assert!(
            matches!(media.members[0].expr, MediaExpr::Deferred(_)),
            "{source}"
        );
        assert_eq!(parse.input.slice(media.members[0].span), Some(condition));
        assert_eq!(media.members[1].expr, MediaExpr::Type(MediaType::Print));
        assert!(media.diagnostics.is_empty());
        assert!(media.diagnostics_emitted > 0);
    }
    let parse = parse_stylesheet_with_options("@media (resolution: 0dpi), print {}", &options);
    let Rule::At(rule) = &parse.stylesheet.rules[0] else {
        panic!("media at-rule");
    };
    let media = rule.media.as_ref().expect("attached media query list");
    assert!(matches!(
        media.members[0].expr,
        MediaExpr::Feature(MediaFeature::Resolution(Some(_)))
    ));
    assert_eq!(media.members[1].expr, MediaExpr::Type(MediaType::Print));
}

#[test]
fn media_at_rule_defers_infinite_resolution_with_capped_diagnostics() {
    let mut options = ParseOptions::stylesheet();
    options.limits.max_diagnostics = 0;
    for condition in [
        "(resolution: infinite)",
        "(resolution: InFiNiTe)",
        "(resolution: \\69nfinite)",
        "not (resolution: infinite)",
        "(not (resolution: infinite))",
    ] {
        let source = format!("@media {condition}, print {{}}");
        let parse = parse_stylesheet_with_options(&source, &options);
        let Rule::At(rule) = &parse.stylesheet.rules[0] else {
            panic!("media at-rule: {source}")
        };
        let media = rule.media.as_ref().expect("attached media query list");
        assert_eq!(media.members.len(), 2, "{source}");
        assert!(
            matches!(media.members[0].expr, MediaExpr::Deferred(_)),
            "{source}"
        );
        assert_eq!(parse.input.slice(media.members[0].span), Some(condition));
        assert_eq!(media.members[1].expr, MediaExpr::Type(MediaType::Print));
        assert!(media.diagnostics.is_empty());
        assert_eq!(media.diagnostics_emitted, 1, "{source}");
    }
    for condition in ["(resolution: infinity)", "(resolution: 1e309dpi)"] {
        let source = format!("@media {condition}, print {{}}");
        let parse = parse_stylesheet_with_options(&source, &options);
        let Rule::At(rule) = &parse.stylesheet.rules[0] else {
            panic!("media at-rule: {source}")
        };
        let media = rule.media.as_ref().expect("attached media query list");
        assert_eq!(media.members.len(), 2, "{source}");
        assert_eq!(media.members[0].expr, MediaExpr::InvalidNotAll);
        assert_eq!(media.members[1].expr, MediaExpr::Type(MediaType::Print));
        assert!(media.diagnostics.is_empty());
        assert_eq!(media.diagnostics_emitted, 1, "{source}");
    }
}

#[test]
fn media_at_rule_keeps_empty_unknown_value_under_negation_with_capped_diagnostics() {
    let mut options = ParseOptions::stylesheet();
    options.limits.max_diagnostics = 0;
    for condition in ["(vendor-feature:)", "(not (vendor-feature:))"] {
        let source = format!("@media {condition}, print {{}}");
        let parse = parse_stylesheet_with_options(&source, &options);
        let Rule::At(rule) = &parse.stylesheet.rules[0] else {
            panic!("media at-rule")
        };
        let media = rule.media.as_ref().expect("attached media query list");
        assert_eq!(media.members.len(), 2);
        if condition.starts_with("(not") {
            assert!(matches!(
                &media.members[0].expr,
                MediaExpr::Not(inner)
                    if matches!(inner.as_ref(), MediaExpr::Feature(MediaFeature::Unknown { .. }))
            ));
        } else {
            assert!(matches!(
                &media.members[0].expr,
                MediaExpr::Feature(MediaFeature::Unknown { .. })
            ));
        }
        assert_eq!(parse.input.slice(media.members[0].span), Some(condition));
        assert_eq!(media.members[1].expr, MediaExpr::Type(MediaType::Print));
        assert!(media.diagnostics.is_empty());
        assert_eq!(media.diagnostics_emitted, 1);
    }
}

#[test]
fn media_at_rule_defers_boolean_orientation_and_ratio_even_with_capped_diagnostics() {
    let mut options = ParseOptions::stylesheet();
    options.limits.max_diagnostics = 0;
    for condition in [
        "(orientation)",
        "(aspect-ratio)",
        "(not (orientation))",
        "(not (aspect-ratio))",
    ] {
        let source = format!("@media {condition}, print {{}}");
        let parse = parse_stylesheet_with_options(&source, &options);
        let Rule::At(rule) = &parse.stylesheet.rules[0] else {
            panic!("media at-rule: {source}")
        };
        let media = rule.media.as_ref().expect("attached media query list");
        assert_eq!(media.members.len(), 2, "{source}");
        assert!(matches!(&media.members[0].expr, MediaExpr::Deferred(_)));
        assert_eq!(media.members[1].expr, MediaExpr::Type(MediaType::Print));
        assert_eq!(parse.input.slice(media.members[0].span), Some(condition));
        assert!(media.diagnostics.is_empty());
        assert!(media.diagnostics_emitted > 0);
    }
}

#[test]
fn media_at_rule_defers_degenerate_ratio_under_negation_with_capped_diagnostics() {
    let mut options = ParseOptions::stylesheet();
    options.limits.max_diagnostics = 0;
    for condition in [
        "(aspect-ratio: 16/0)",
        "(aspect-ratio: 0/0)",
        "not (aspect-ratio: 16/0)",
        "(not (aspect-ratio: 16/0))",
    ] {
        let source = format!("@media {condition}, print {{}}");
        let parse = parse_stylesheet_with_options(&source, &options);
        let Rule::At(rule) = &parse.stylesheet.rules[0] else {
            panic!("media at-rule: {source}")
        };
        let media = rule.media.as_ref().expect("attached media query list");
        assert_eq!(media.members.len(), 2, "{source}");
        assert!(
            matches!(media.members[0].expr, MediaExpr::Deferred(_)),
            "{source}"
        );
        assert_eq!(parse.input.slice(media.members[0].span), Some(condition));
        assert_eq!(media.members[1].expr, MediaExpr::Type(MediaType::Print));
        assert!(media.diagnostics.is_empty());
        assert_eq!(media.diagnostics_emitted, 1, "{source}");
    }
}

#[test]
fn media_at_rule_attaches_reversed_width_comparison_and_keeps_neighbor() {
    let parse = parse_stylesheet_with_options(
        "@media (600px < width), print {}",
        &ParseOptions::stylesheet(),
    );
    let Rule::At(rule) = &parse.stylesheet.rules[0] else {
        panic!("media at-rule")
    };
    let media = rule.media.as_ref().expect("attached media query list");
    assert_eq!(media.members.len(), 2);
    let MediaExpr::Feature(MediaFeature::Dimension {
        axis: MediaAxis::Width,
        comparison: Some(MediaComparison::Greater),
        value: Some(length),
    }) = &media.members[0].expr
    else {
        panic!("typed reversed width comparison")
    };
    assert_eq!(length.value.value(), 600.0);
    assert_eq!(media.members[1].expr, MediaExpr::Type(MediaType::Print));
    assert_eq!(
        parse.input.slice(media.members[0].span),
        Some("(600px < width)")
    );
}

#[test]
fn model_stylesheet_keeps_style_rules_in_source_order_after_syntax_recovery() {
    let parse = parse_stylesheet_with_options(
        "div; span { color: blue; } a { color: red; }",
        &ParseOptions::stylesheet(),
    );

    assert_eq!(parse.stylesheet.rules.len(), 2);
    assert_eq!(parse.diagnostics.len(), 1);

    let Rule::Style(first) = &parse.stylesheet.rules[0] else {
        panic!("expected recovered first surviving rule to be a style rule");
    };
    let Rule::Style(second) = &parse.stylesheet.rules[1] else {
        panic!("expected recovered second surviving rule to be a style rule");
    };

    let first_span = first.selectors.span().expect("selector span");
    assert_eq!(
        parse.input.slice(first_span).expect("selector source"),
        "span "
    );
    let second_span = second.selectors.span().expect("selector span");
    assert_eq!(
        parse.input.slice(second_span).expect("selector source"),
        "a "
    );
}

#[test]
fn model_spans_cover_stylesheet_rules_declarations_and_value_nodes() {
    let parse = parse_stylesheet_with_options(
        "  div { color: blue !important; width: calc(1px + 2px); }  ",
        &ParseOptions::stylesheet(),
    );

    assert_eq!(
        parse
            .input
            .slice(parse.stylesheet.debug_span().expect("stylesheet span"))
            .expect("stylesheet slice"),
        "  div { color: blue !important; width: calc(1px + 2px); }  "
    );

    let Rule::Style(rule) = &parse.stylesheet.rules[0] else {
        panic!("expected first rule to be a style rule");
    };
    assert_eq!(
        parse.input.slice(rule.span()).expect("rule slice"),
        "div { color: blue !important; width: calc(1px + 2px); }"
    );
    let selector_span = rule.selectors.span().expect("selector span");
    assert_eq!(
        parse.input.slice(selector_span).expect("selector slice"),
        "div "
    );

    let color = &rule.declarations.declarations[0];
    assert_eq!(
        parse.input.slice(color.span()).expect("declaration slice"),
        "color: blue !important;"
    );
    assert_eq!(
        parse
            .input
            .slice(color.name.debug_span().expect("property span"))
            .expect("property slice"),
        "color"
    );
    assert_eq!(
        parse.input.slice(color.value.span()).expect("value slice"),
        " blue "
    );
    assert_eq!(
        parse
            .input
            .slice(color.important.as_ref().expect("important").span())
            .expect("important slice"),
        "!important"
    );
    assert_eq!(
        parse
            .input
            .slice(color.value.components[1].span())
            .expect("value token slice"),
        "blue"
    );

    let width = &rule.declarations.declarations[1];
    let ValueComponent::Function(function) = &width.value.components[1] else {
        panic!("expected function component");
    };
    assert_eq!(
        parse.input.slice(function.span()).expect("function slice"),
        "calc(1px + 2px)"
    );
    assert_eq!(
        parse
            .input
            .slice(function.name.debug_span().expect("function name span"))
            .expect("function name slice"),
        "calc"
    );
}

#[test]
fn model_declarations_are_structured_and_preserve_order() {
    let parse = parse_stylesheet_with_options(
        "div { --Brand: red; COLOR: blue !important; font-size: 16px; }",
        &ParseOptions::stylesheet(),
    );

    let Rule::Style(rule) = &parse.stylesheet.rules[0] else {
        panic!("expected first rule to be a style rule");
    };
    let declarations = &rule.declarations.declarations;

    assert_eq!(declarations.len(), 3);
    assert_eq!(
        declarations
            .iter()
            .map(|declaration| declaration.name.text.as_deref())
            .collect::<Vec<_>>(),
        vec![Some("--Brand"), Some("color"), Some("font-size")]
    );

    assert_eq!(declarations[0].name.kind, PropertyNameKind::Custom);
    assert_eq!(declarations[1].name.kind, PropertyNameKind::Standard);
    assert_eq!(declarations[2].name.kind, PropertyNameKind::Standard);

    let important = declarations[1]
        .important
        .as_ref()
        .expect("important annotation");
    assert_eq!(
        parse
            .input
            .slice(important.span)
            .expect("important annotation slice"),
        "!important"
    );
    assert_eq!(
        parse
            .input
            .slice(declarations[1].value.span)
            .expect("value slice"),
        " blue "
    );
    assert!(!declaration_value_contains_important(
        &declarations[1].value.components
    ));
}

#[test]
fn empty_value_after_important_extraction_uses_zero_length_value_span() {
    let parse =
        parse_stylesheet_with_options("div { color:!important; }", &ParseOptions::stylesheet());

    let Rule::Style(rule) = &parse.stylesheet.rules[0] else {
        panic!("expected first rule to be a style rule");
    };
    let declaration = &rule.declarations.declarations[0];

    assert!(declaration.value.components.is_empty());
    assert_eq!(declaration.value.span.start, declaration.value.span.end);
    assert_eq!(
        declaration
            .important
            .as_ref()
            .expect("important annotation")
            .span,
        parse.input.span(12, 22).expect("important span")
    );
}

#[test]
fn model_value_components_cover_representative_forms() {
    let parse = parse_stylesheet_with_options(
        "div { value: 0.5 10px 5% \"hi\" #abc url(foo) calc(1px + 2px) [x]; }",
        &ParseOptions::stylesheet(),
    );

    let Rule::Style(rule) = &parse.stylesheet.rules[0] else {
        panic!("expected first rule to be a style rule");
    };
    let declaration = &rule.declarations.declarations[0];
    let significant = declaration
        .value
        .components
        .iter()
        .filter(|value| !matches!(value, ValueComponent::Token(ValueToken::Whitespace { .. })))
        .collect::<Vec<_>>();

    assert!(matches!(
        significant[0],
        ValueComponent::Token(ValueToken::Number {
            kind: CssNumericKind::Number,
            ..
        })
    ));
    assert!(matches!(
        significant[1],
        ValueComponent::Token(ValueToken::Dimension {
            kind: CssNumericKind::Integer,
            ..
        })
    ));
    assert!(matches!(
        significant[2],
        ValueComponent::Token(ValueToken::Percentage {
            kind: CssNumericKind::Integer,
            ..
        })
    ));
    assert!(matches!(
        significant[3],
        ValueComponent::Token(ValueToken::String { .. })
    ));
    assert!(matches!(
        significant[4],
        ValueComponent::Token(ValueToken::Hash { .. })
    ));
    assert!(matches!(
        significant[5],
        ValueComponent::Token(ValueToken::Url { .. })
    ));

    let ValueComponent::Function(function) = significant[6] else {
        panic!("expected function component");
    };
    assert_eq!(function.name.text.as_deref(), Some("calc"));
    assert!(matches!(
        function.components.as_slice(),
        [
            ValueComponent::Token(ValueToken::Dimension { .. }),
            ValueComponent::Token(ValueToken::Whitespace { .. }),
            ValueComponent::Token(ValueToken::Delim { value: '+', .. }),
            ValueComponent::Token(ValueToken::Whitespace { .. }),
            ValueComponent::Token(ValueToken::Dimension { .. }),
        ]
    ));

    let ValueComponent::SimpleBlock(block) = significant[7] else {
        panic!("expected simple block component");
    };
    assert_eq!(block.kind, CssBlockKind::Square);
    assert!(matches!(
        block.components.as_slice(),
        [ValueComponent::Token(ValueToken::Ident { .. })]
    ));
}

#[test]
fn model_rule_declaration_and_value_serializers_are_stable() {
    let parse = parse_stylesheet_with_options(
        "div { color: blue !important; } @unknown foo;",
        &ParseOptions::stylesheet(),
    );

    let Rule::Style(style_rule) = &parse.stylesheet.rules[0] else {
        panic!("expected first rule to be a style rule");
    };
    let declaration = &style_rule.declarations.declarations[0];
    let Rule::At(at_rule) = &parse.stylesheet.rules[1] else {
        panic!("expected second rule to be an at-rule");
    };

    assert_eq!(
        serialize_rule_for_snapshot(&parse.input, &Rule::Style(style_rule.clone())),
        concat!(
            "rule style @0..31\n",
            "  selectors\n",
            "    result: parsed\n",
            "    span: @0..4\n",
            "    selector[0] @0..3 specificity=(0,0,1)\n",
            "      compound[0] @0..3 specificity=(0,0,1)\n",
            "        - type(\"div\") node=@0..3 name=@0..3\n",
            "  declarations @4..31\n",
            "    declaration[0] @6..29\n",
            "      name(kind=standard, text=\"color\") @6..11\n",
            "      value @12..18\n",
            "        - whitespace @12..13\n",
            "        - ident(\"blue\") @13..17\n",
            "        - whitespace @17..18\n",
            "      important @18..28\n",
        )
    );

    assert_eq!(
        serialize_rule_for_snapshot(&parse.input, &Rule::At(at_rule.clone())),
        concat!(
            "rule at(name=\"unknown\") @32..45\n",
            "  prelude @40..44\n",
            "    - token(whitespace) @40..41\n",
            "    - token(ident(\"foo\")) @41..44\n",
            "  block @<none>\n",
        )
    );

    assert_eq!(
        serialize_declaration_for_snapshot(&parse.input, declaration),
        concat!(
            "declaration @6..29\n",
            "  name(kind=standard, text=\"color\") @6..11\n",
            "  value @12..18\n",
            "    - whitespace @12..13\n",
            "    - ident(\"blue\") @13..17\n",
            "    - whitespace @17..18\n",
            "  important @18..28\n",
        )
    );

    assert_eq!(
        serialize_value_for_snapshot(&parse.input, &declaration.value),
        concat!(
            "value @12..18\n",
            "  - whitespace @12..13\n",
            "  - ident(\"blue\") @13..17\n",
            "  - whitespace @17..18\n",
        )
    );
}

#[test]
fn model_style_rules_carry_structured_selector_results() {
    let parse = parse_stylesheet_with_options(
        "div, span { color: blue; } a:is(.hero) { color: red; } [lang=] { color: green; }",
        &ParseOptions::stylesheet(),
    );

    let Rule::Style(parsed) = &parse.stylesheet.rules[0] else {
        panic!("expected first rule to be a style rule");
    };
    let Rule::Style(unsupported) = &parse.stylesheet.rules[1] else {
        panic!("expected second rule to be a style rule");
    };
    let Rule::Style(invalid) = &parse.stylesheet.rules[2] else {
        panic!("expected third rule to be a style rule");
    };

    assert!(matches!(
        parsed.selectors,
        SelectorListParseResult::Parsed(_)
    ));
    assert!(matches!(
        unsupported.selectors,
        SelectorListParseResult::Unsupported(_)
    ));
    assert!(matches!(
        invalid.selectors,
        SelectorListParseResult::Invalid(_)
    ));
}

#[test]
fn model_projects_selector_diagnostics_in_model_traversal_order() {
    let source = "a:is(.hero) { color: red; } div; [lang=] { color: blue; }";
    let parse = parse_stylesheet_with_options(source, &ParseOptions::stylesheet());

    assert_eq!(parse.diagnostics.len(), 3);
    assert_eq!(parse.diagnostics[0].kind, DiagnosticKind::UnexpectedToken);
    assert_eq!(
        parse.diagnostics[1].kind,
        DiagnosticKind::UnsupportedSelector
    );
    assert_eq!(parse.diagnostics[1].severity, DiagnosticSeverity::Warning);
    assert_eq!(parse.diagnostics[2].kind, DiagnosticKind::InvalidSelector);
    assert_eq!(parse.diagnostics[2].severity, DiagnosticSeverity::Error);

    assert_eq!(parse.diagnostics[1].byte_offset, 0);
    assert_eq!(
        parse.diagnostics[1].message,
        "unsupported selector feature(s): functional-pseudo-class, forgiving-selector-list"
    );
    assert_eq!(
        parse.diagnostics[2].byte_offset,
        source.find("[lang=]").unwrap()
    );
    assert_eq!(
        parse.diagnostics[2].message,
        "invalid selector: missing-attribute-value"
    );
    assert_eq!(parse.stats.diagnostics_emitted, 3);
}

#[test]
fn model_preserves_selector_limit_accounting_and_diagnostic_caps() {
    let mut limited = ParseOptions::stylesheet();
    limited.limits.max_selector_segments_per_selector = 0;
    let limit = parse_stylesheet_with_options("div { color: red; }", &limited);

    assert_eq!(limit.diagnostics.len(), 1);
    assert_eq!(limit.diagnostics[0].kind, DiagnosticKind::LimitExceeded);
    assert_eq!(limit.diagnostics[0].severity, DiagnosticSeverity::Error);
    assert!(limit.stats.hit_limit);
    assert_eq!(limit.stats.diagnostics_emitted, 1);

    let mut capped = ParseOptions::stylesheet();
    capped.limits.max_diagnostics = 0;
    let capped_parse = parse_stylesheet_with_options("a:hover { color: red; }", &capped);
    assert!(capped_parse.diagnostics.is_empty());
    assert_eq!(capped_parse.stats.diagnostics_emitted, 1);

    let mut disabled = ParseOptions::stylesheet();
    disabled.collect_diagnostics = false;
    let disabled_parse = parse_stylesheet_with_options("a:hover { color: red; }", &disabled);
    assert!(disabled_parse.diagnostics.is_empty());
    assert_eq!(disabled_parse.stats.diagnostics_emitted, 1);
}

#[test]
fn model_retains_invalid_and_unsupported_selector_states_and_diagnostics() {
    let parse = parse_stylesheet_with_options(
        "a:hover { color: red; } [lang=] { color: blue; }",
        &ParseOptions::stylesheet(),
    );
    let Rule::Style(unsupported) = &parse.stylesheet.rules[0] else {
        panic!("expected unsupported style rule");
    };
    let Rule::Style(invalid) = &parse.stylesheet.rules[1] else {
        panic!("expected invalid style rule");
    };

    assert!(matches!(
        unsupported.selectors,
        SelectorListParseResult::Unsupported(_)
    ));
    assert!(matches!(
        invalid.selectors,
        SelectorListParseResult::Invalid(_)
    ));
    assert_eq!(
        parse
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind)
            .collect::<Vec<_>>(),
        vec![
            DiagnosticKind::UnsupportedSelector,
            DiagnosticKind::InvalidSelector
        ]
    );
}

fn declaration_value_contains_important(values: &[ValueComponent]) -> bool {
    values.iter().any(|value| match value {
        ValueComponent::Token(token) => match token {
            ValueToken::Delim { value: '!', .. } => true,
            ValueToken::Ident { text, .. } => text
                .text
                .as_deref()
                .map(|text| text.eq_ignore_ascii_case("important"))
                .unwrap_or(false),
            _ => false,
        },
        _ => false,
    })
}

#[test]
fn aj8_shared_semantic_classifier_and_partial_authored_resource_evidence() {
    for (text, name, reason) in [
        (
            r"@\69mport 'a.css';",
            "import",
            crate::AtRuleSkipReason::ImportDeferred,
        ),
        (
            r"@\6d edia screen {}",
            "media",
            crate::AtRuleSkipReason::MediaConditional,
        ),
        (
            r"@\5c 69mport 'a.css';",
            r"\69mport",
            crate::AtRuleSkipReason::Unknown,
        ),
    ] {
        let parse = parse_stylesheet_with_options(text, &ParseOptions::stylesheet());
        let Rule::At(rule) = &parse.stylesheet.rules[0] else {
            panic!("at-rule")
        };
        assert_eq!(rule.name.as_deref(), Some(name));
        assert_eq!(crate::classify_at_rule(rule), reason);
    }
    let mut options = ParseOptions::stylesheet();
    options.limits.max_stylesheet_input_bytes = 25;
    let parse = parse_stylesheet_with_options("@import 'kept.css'; p{color:red}", &options);
    assert_eq!(
        parse.completion(),
        super::StylesheetParseCompletion::ResourceLimited
    );
    assert!(parse.input.as_str().contains("kept.css"));
    println!("parameter_rows=4");
}

#[test]
fn aq4_group_recovery_discards_complete_custom_declaration_values() {
    let mut options = ParseOptions::stylesheet();
    options.limits.max_diagnostics = 0;
    for source in [
        "@media screen { --x: {} p { color:red }; p { width:1px } }",
        r#"@\6d edia screen { \2d \2d x /**/ : f(";",[;]) {x:; } p{color:red}; p { width:1px } }"#,
        "@media screen { --x: () [;] {a:b} p {color:red}; p { width:1px } }",
    ] {
        let parse = parse_stylesheet_with_options(source, &options);
        assert_eq!(
            parse.completion(),
            super::StylesheetParseCompletion::Complete
        );
        let Rule::At(group) = &parse.stylesheet.rules[0] else {
            panic!()
        };
        assert_eq!(group.children.len(), 1, "{source}");
        let child = &group.children[0];
        assert_eq!(child.parent_distance, 1);
        assert_eq!(
            parse.input.slice(child.rule.span()),
            Some("p { width:1px }")
        );
        assert_eq!(child.rule.span().input_id, parse.input.id());
        assert_eq!(
            (parse.stats.rules_emitted, parse.stats.declarations_emitted),
            (1, 0)
        );
    }
    let sheet = parse_stylesheet("@media screen { --x: {} p{color:red} } b{color:blue}");
    let Rule::At(group) = &sheet.rules[0] else {
        panic!()
    };
    assert!(group.children.is_empty());
    assert!(matches!(sheet.rules[1], Rule::Style(_)));
    let eof = parse_stylesheet("@media screen { --x: f({} p{color:red}");
    let Rule::At(group) = &eof.rules[0] else {
        panic!()
    };
    assert!(group.children.is_empty());
}

#[test]
fn aq4_nested_groups_share_rule_budget_and_authored_url_observation() {
    let source =
        "@media screen { @media (width) { p { background-image:url(a.png) } } } b{color:red}";
    let mut options = ParseOptions::stylesheet();
    options.limits.max_rules = 4;
    let parsed = parse_stylesheet_with_options(source, &options);
    let Rule::At(root) = &parsed.stylesheet.rules[0] else {
        panic!()
    };
    assert_eq!(root.children.len(), 2);
    assert_eq!(root.children[1].parent_distance, 1);
    let report =
        crate::resource_references::discover_stylesheet_resource_references(&parsed, &options);
    assert_eq!(report.references.len(), 1);
    assert_eq!(report.references[0].span.input_id, parsed.input.id());
    options.limits.max_rules = 3;
    let limited = parse_stylesheet_with_options(source, &options);
    assert_eq!(
        limited.completion(),
        super::StylesheetParseCompletion::ResourceLimited
    );
    let Rule::At(root) = &limited.stylesheet.rules[0] else {
        panic!()
    };
    assert!(root.children.is_empty());
}
