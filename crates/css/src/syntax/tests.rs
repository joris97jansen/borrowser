use super::{
    CompatSelector, CssComponentValue, CssRule, DiagnosticKind, ParseOptions, SyntaxLimits,
    parse_declarations, parse_declarations_with_options, parse_stylesheet,
    parse_stylesheet_with_options, tokenize_str_with_options,
};

#[test]
fn declaration_accounting_regressions_hosted_bytes_and_selectorless_block() {
    let raw = include_bytes!(
        "../../tests/regressions/css_fuzz/rg-css-parser-discarded-rule-declaration-count-2026-12-06/input.bin"
    );
    assert_eq!(raw.len(), 45);
    assert_eq!(super::derive_css_fuzz_seed(raw), 1830885892121121179);
    let decoded = String::from_utf8_lossy(raw).into_owned();
    assert_eq!(decoded.len(), 61);
    let limits = SyntaxLimits {
        max_stylesheet_input_bytes: 16 * 1024,
        max_declaration_list_input_bytes: 16 * 1024,
        max_lexical_tokens: 16 * 1024,
        max_rules: 256,
        max_selectors_per_rule: 128,
        max_selector_component_values: 1024,
        max_selector_segments_per_selector: 64,
        max_simple_selectors_per_compound: 64,
        max_declarations_per_rule: 256,
        max_component_values_per_container: 1024,
        max_component_nesting_depth: 64,
        max_diagnostics: 64,
    };
    let config = super::CssParserFuzzConfig {
        seed: super::derive_css_fuzz_seed(raw),
        max_input_bytes: 4 * 1024,
        max_decoded_bytes: 16 * 1024,
        max_rules_observed: 256,
        max_declarations_observed: 2048,
        max_component_values_observed: 8192,
        max_diagnostics_observed: 64,
        syntax_limits: limits.clone(),
    };
    let parsed = parse_stylesheet_with_options(
        &decoded,
        &ParseOptions {
            limits,
            ..ParseOptions::stylesheet()
        },
    );
    assert_eq!(parsed.input.as_str(), decoded);
    assert!(parsed.stylesheet.rules.is_empty());
    assert_eq!(
        (
            parsed.stats.rules_emitted,
            parsed.stats.declarations_emitted
        ),
        (0, 0)
    );
    assert!(!parsed.stats.hit_limit && !parsed.stats.had_invariant_violation);
    assert_eq!(
        parsed
            .diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.kind, diagnostic.byte_offset))
            .collect::<Vec<_>>(),
        vec![
            (DiagnosticKind::UnexpectedToken, 31),
            (DiagnosticKind::UnexpectedToken, 33),
            (DiagnosticKind::UnexpectedToken, 36),
        ]
    );
    let replay = super::run_seeded_parser_fuzz_case(raw, config).unwrap();
    assert_eq!(
        replay.termination,
        super::CssParserFuzzTermination::Completed
    );
    assert_eq!(
        (replay.rules_observed, replay.declarations_observed),
        (0, 0)
    );
    assert_eq!(replay.diagnostics_observed, 3);

    let minimal = parse_stylesheet_with_options("{ color: red; }", &ParseOptions::stylesheet());
    assert!(minimal.stylesheet.rules.is_empty());
    assert_eq!(
        (
            minimal.stats.rules_emitted,
            minimal.stats.declarations_emitted
        ),
        (0, 0)
    );
    assert_eq!(minimal.diagnostics.len(), 1);
    assert_eq!(minimal.diagnostics[0].kind, DiagnosticKind::UnexpectedToken);
    assert_eq!(minimal.diagnostics[0].byte_offset, 0);
}

#[test]
fn declaration_accounting_regressions_discarded_blocks_and_retained_siblings() {
    for (source, expected_names) in [
        ("{ color: red; } { width: 1px; }", vec![]),
        (
            "a { color: red; } { width: 1px; } b { height: 2px; }",
            vec!["color", "height"],
        ),
        (
            "a { color: f([{}]); } { width: calc(1px); } b { height: 2px; }",
            vec!["color", "height"],
        ),
        ("{ width: calc(1px;", vec![]),
    ] {
        let parsed = parse_stylesheet_with_options(source, &ParseOptions::stylesheet());
        assert_eq!(parsed.input.as_str(), source);
        assert!(!parsed.stats.had_invariant_violation, "{source:?}");
        assert_eq!(
            parsed.stylesheet.rules.len(),
            expected_names.len(),
            "{source:?}"
        );
        assert_eq!(
            parsed.stats.rules_emitted,
            expected_names.len(),
            "{source:?}"
        );
        assert_eq!(
            parsed.stats.declarations_emitted,
            expected_names.len(),
            "{source:?}"
        );
        let actual_names = parsed
            .stylesheet
            .rules
            .iter()
            .map(|rule| match rule {
                CssRule::Qualified(rule) => {
                    assert_eq!(rule.block.declarations.len(), 1);
                    let declaration = &rule.block.declarations[0];
                    assert_eq!(declaration.span.input_id, parsed.input.id());
                    declaration
                        .name
                        .resolve(&parsed.input)
                        .unwrap()
                        .into_owned()
                }
                CssRule::At(_) => panic!("expected qualified rule"),
            })
            .collect::<Vec<_>>();
        assert_eq!(actual_names, expected_names, "{source:?}");
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.kind == DiagnosticKind::UnexpectedToken),
            "{source:?}"
        );
    }
}

#[test]
fn declaration_accounting_regressions_retained_at_rules_limits_and_inline_lists() {
    let parsed = parse_stylesheet_with_options(
        "@media print { color: red; } a { width: 1px; height: 2px; }",
        &ParseOptions::stylesheet(),
    );
    assert_eq!(parsed.stylesheet.rules.len(), 2);
    assert!(matches!(parsed.stylesheet.rules[0], CssRule::At(_)));
    let CssRule::Qualified(rule) = &parsed.stylesheet.rules[1] else {
        panic!("expected retained qualified rule")
    };
    assert_eq!(
        rule.block
            .declarations
            .iter()
            .map(|declaration| declaration
                .name
                .resolve(&parsed.input)
                .unwrap()
                .into_owned())
            .collect::<Vec<_>>(),
        ["width", "height"]
    );
    assert_eq!(
        (
            parsed.stats.rules_emitted,
            parsed.stats.declarations_emitted
        ),
        (2, 2)
    );

    let mut options = ParseOptions::stylesheet();
    options.limits.max_declarations_per_rule = 1;
    let limited =
        parse_stylesheet_with_options("{ width: 1px; height: 2px; } a { color: red; }", &options);
    assert_eq!(limited.stylesheet.rules.len(), 1);
    assert_eq!(
        (
            limited.stats.rules_emitted,
            limited.stats.declarations_emitted
        ),
        (1, 1)
    );
    assert!(limited.stats.hit_limit);
    assert!(
        limited
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == DiagnosticKind::LimitExceeded)
    );

    options.limits.max_rules = 1;
    let rule_limited = parse_stylesheet_with_options(
        "{ width: 1px; } a { color: red; } b { height: 2px; }",
        &options,
    );
    assert_eq!(rule_limited.stylesheet.rules.len(), 1);
    assert_eq!(
        (
            rule_limited.stats.rules_emitted,
            rule_limited.stats.declarations_emitted
        ),
        (1, 1)
    );
    assert!(rule_limited.stats.hit_limit);

    let inline = super::parse_declaration_list_structured(
        "color: red; width: 1px;",
        19,
        &ParseOptions::style_attribute(),
    );
    assert_eq!(inline.declarations.len(), 2);
    assert_eq!(inline.stats.declarations_emitted, 2);
    assert!(!inline.stats.had_invariant_violation);
}

#[test]
fn component_boundary_regressions_original_hosted_reproducer() {
    let bytes = include_bytes!(
        "../../tests/regressions/css_fuzz/rg-css-parser-unterminated-function-brace-eof-2026-12-06/input.bin"
    );
    assert_eq!(bytes.len(), 54);
    let source = std::str::from_utf8(bytes).unwrap();
    let result = parse_stylesheet_with_options(source, &ParseOptions::stylesheet());
    assert_eq!(result.input.as_str(), source);
    assert_eq!(result.stylesheet.rules.len(), 1);
    assert!(!result.stats.had_invariant_violation);
    assert!(!result.stats.hit_limit);
    assert_eq!(result.stats.rules_emitted, 1);
    assert_eq!(result.stats.declarations_emitted, 1);
    let CssRule::Qualified(rule) = &result.stylesheet.rules[0] else {
        panic!("expected qualified rule")
    };
    assert_eq!((rule.span.start, rule.span.end), (0, 54));
    assert_eq!((rule.block.span.start, rule.block.span.end), (2, 54));
    let declaration = &rule.block.declarations[0];
    assert_eq!((declaration.span.start, declaration.span.end), (4, 54));
    assert_eq!(
        (declaration.value_span.start, declaration.value_span.end),
        (15, 54)
    );
    let outer = declaration
        .value
        .iter()
        .find_map(|value| match value {
            CssComponentValue::Function(function) => Some(function),
            _ => None,
        })
        .unwrap();
    assert_eq!((outer.span.start, outer.span.end), (16, 54));
    let inner = outer
        .value
        .iter()
        .find_map(|value| match value {
            CssComponentValue::Function(function) => Some(function),
            _ => None,
        })
        .unwrap();
    assert_eq!((inner.span.start, inner.span.end), (32, 50));
    assert_eq!(
        &source[outer.span.start..outer.span.end],
        "linear-gradient(realc(100% - 2rem); }\n"
    );
    assert_eq!(result.diagnostics.len(), 2);
    assert!(
        result
            .diagnostics
            .iter()
            .all(|d| d.kind == DiagnosticKind::UnexpectedEof)
    );
    assert!(!result.to_debug_snapshot().contains("token(eof)"));
}

#[test]
fn component_boundary_regressions_mixed_delimiters_and_later_siblings() {
    fn check_components(
        values: &[CssComponentValue],
        parent: super::CssSpan,
        input: &super::CssInput,
    ) {
        let mut previous_end = parent.start;
        for value in values {
            let span = match value {
                CssComponentValue::PreservedToken(token) => token.span,
                CssComponentValue::SimpleBlock(block) => {
                    check_components(&block.value, block.span, input);
                    block.span
                }
                CssComponentValue::Function(function) => {
                    check_components(&function.value, function.span, input);
                    function.span
                }
            };
            assert_eq!(span.input_id, input.id());
            assert!(span.start >= previous_end && span.end <= parent.end);
            assert!(input.as_str().is_char_boundary(span.start));
            assert!(input.as_str().is_char_boundary(span.end));
            previous_end = span.end;
        }
    }
    for (source, complete) in [
        ("a { color: f([{}]); width: 1px; } b { height: 2px; }", true),
        ("a { color: f([}); width: 1px; }", false),
        ("a { color: f([; }\n", false),
        ("a { color: f([x]); width: 1px; } b { height: 2px; }", true),
        (
            "a { color: f(([x])); width: 1px; } b { height: 2px; }",
            true,
        ),
    ] {
        let result = parse_stylesheet_with_options(source, &ParseOptions::stylesheet());
        assert!(
            !result.stats.had_invariant_violation,
            "{source:?}: {:?}",
            result.diagnostics
        );
        assert_eq!(result.input.as_str(), source);
        assert_eq!(
            result.stylesheet.rules.len(),
            if complete { 2 } else { 1 },
            "{source:?}"
        );
        let CssRule::Qualified(first) = &result.stylesheet.rules[0] else {
            panic!("expected first rule")
        };
        assert_eq!(
            first.block.declarations.len(),
            if complete { 2 } else { 1 },
            "{source:?}"
        );
        assert_eq!(
            first.block.declarations[0]
                .name
                .resolve(&result.input)
                .as_deref(),
            Some("color")
        );
        let declaration = &first.block.declarations[0];
        assert!(declaration.span.start >= first.block.span.start);
        assert!(declaration.span.end <= first.block.span.end);
        assert!(declaration.value_span.start >= declaration.span.start);
        assert!(declaration.value_span.end <= declaration.span.end);
        check_components(&declaration.value, declaration.value_span, &result.input);
        let outer = declaration
            .value
            .iter()
            .find_map(|value| match value {
                CssComponentValue::Function(function) => Some(function),
                _ => None,
            })
            .expect("function component");
        let square = outer.value.iter().find_map(|value| match value {
            CssComponentValue::SimpleBlock(block) if block.kind == super::CssBlockKind::Square => {
                Some(block)
            }
            _ => None,
        });
        if source.contains("f([{}])") || source.contains("f([x])") || !complete {
            let square = square.unwrap_or_else(|| {
                panic!("square component absent in {source:?}: {:?}", outer.value)
            });
            assert!(square.span.start >= outer.span.start && square.span.end <= outer.span.end);
            if source.contains("[{}]") {
                assert!(square.value.iter().any(|value| matches!(value,
                    CssComponentValue::SimpleBlock(block) if block.kind == super::CssBlockKind::Curly)));
            }
            if !complete {
                assert_eq!(
                    (
                        first.span.end,
                        first.block.span.end,
                        declaration.span.end,
                        outer.span.end,
                        square.span.end
                    ),
                    (
                        source.len(),
                        source.len(),
                        source.len(),
                        source.len(),
                        source.len()
                    )
                );
                assert!(square.value.iter().any(|value| matches!(value,
                    CssComponentValue::PreservedToken(token)
                        if matches!(token.kind, super::CssTokenKind::RightCurlyBracket))));
                if source.contains("[})") {
                    assert!(square.value.iter().any(|value| matches!(value,
                        CssComponentValue::PreservedToken(token)
                            if matches!(token.kind, super::CssTokenKind::RightParenthesis))));
                }
            }
        } else {
            assert!(outer.value.iter().any(|value| matches!(value,
                CssComponentValue::SimpleBlock(block) if block.kind == super::CssBlockKind::Parenthesis)));
        }
        if complete {
            assert_eq!(
                first.block.declarations[1]
                    .name
                    .resolve(&result.input)
                    .as_deref(),
                Some("width")
            );
            let CssRule::Qualified(second) = &result.stylesheet.rules[1] else {
                panic!("expected second rule")
            };
            assert_eq!(second.block.declarations.len(), 1);
            assert_eq!(
                second.block.declarations[0]
                    .name
                    .resolve(&result.input)
                    .as_deref(),
                Some("height")
            );
            assert!(first.span.end <= second.span.start);
        }
    }
}

#[test]
fn component_boundary_regressions_inline_utf8_and_limits() {
    for source in ["color: f([é]); width: 1px;", "color: f([é; width: 1px;"] {
        let complete = source.contains("[é])");
        let parsed = super::parser::parse_declaration_list_structured(
            source,
            17,
            &ParseOptions::style_attribute(),
        );
        assert!(!parsed.stats.had_invariant_violation);
        assert_eq!(parsed.input.as_str(), source);
        assert_eq!(parsed.declarations.len(), if complete { 2 } else { 1 });
        assert_eq!(
            parsed.declarations[0]
                .name
                .resolve(&parsed.input)
                .as_deref(),
            Some("color")
        );
        for declaration in &parsed.declarations {
            assert_eq!(declaration.span.input_id, parsed.input.id());
            assert!(source.is_char_boundary(declaration.span.start));
            assert!(source.is_char_boundary(declaration.span.end));
        }
        let outer = parsed.declarations[0]
            .value
            .iter()
            .find_map(|value| match value {
                CssComponentValue::Function(function) => Some(function),
                _ => None,
            })
            .expect("inline function");
        let square = outer
            .value
            .iter()
            .find_map(|value| match value {
                CssComponentValue::SimpleBlock(block)
                    if block.kind == super::CssBlockKind::Square =>
                {
                    Some(block)
                }
                _ => None,
            })
            .expect("inline square block");
        assert_eq!(
            (outer.span.input_id, square.span.input_id),
            (parsed.input.id(), parsed.input.id())
        );
        assert!(outer.span.start <= square.span.start && square.span.end <= outer.span.end);
        assert!(
            source.is_char_boundary(outer.span.start) && source.is_char_boundary(square.span.start)
        );
        assert!(
            source.is_char_boundary(outer.span.end) && source.is_char_boundary(square.span.end)
        );
        for value in &square.value {
            let span = match value {
                CssComponentValue::PreservedToken(token) => token.span,
                CssComponentValue::SimpleBlock(block) => block.span,
                CssComponentValue::Function(function) => function.span,
            };
            assert_eq!(span.input_id, parsed.input.id());
            assert!(span.start >= square.span.start && span.end <= square.span.end);
            assert!(source.is_char_boundary(span.start) && source.is_char_boundary(span.end));
        }
        if complete {
            assert_eq!(
                parsed.declarations[1]
                    .name
                    .resolve(&parsed.input)
                    .as_deref(),
                Some("width")
            );
            assert!(parsed.declarations[0].span.end <= parsed.declarations[1].span.start);
        } else {
            assert_eq!(
                (
                    parsed.declarations[0].span.end,
                    outer.span.end,
                    square.span.end
                ),
                (source.len(), source.len(), source.len())
            );
            assert!(source[square.span.start..square.span.end].contains("width"));
        }
        assert!(parsed.diagnostics.iter().all(|d| d.byte_offset >= 17));
        if source == "color: f([é; width: 1px;" {
            assert!(
                parsed
                    .diagnostics
                    .iter()
                    .any(|d| { d.kind == DiagnosticKind::UnexpectedEof && d.byte_offset >= 17 })
            );
        }
    }
    let mut options = ParseOptions::stylesheet();
    options.collect_diagnostics = false;
    options.limits.max_diagnostics = 0;
    options.limits.max_component_nesting_depth = 1;
    let result = parse_stylesheet_with_options("a { color: f(g([x])); width: 1px; }", &options);
    assert!(result.stats.hit_limit);
    assert!(!result.stats.had_invariant_violation);
    assert!(result.diagnostics.is_empty());
}

#[test]
fn component_boundary_regressions_indexed_limit_recovery() {
    for (source, depth, components) in [
        ("a { color: f([x]); width:1px; }", 1, 4096),
        ("a { color: f(a b c); width:1px; }", 256, 2),
        ("a { color: [a b c]; width:1px; }", 256, 2),
        ("a { color: (a b c); width:1px; }", 256, 2),
    ] {
        let mut options = ParseOptions::stylesheet();
        options.limits.max_component_nesting_depth = depth;
        options.limits.max_component_values_per_container = components;
        let parsed = parse_stylesheet_with_options(source, &options);
        assert!(parsed.stats.hit_limit, "{source:?}");
        assert!(!parsed.stats.had_invariant_violation, "{source:?}");
        assert_eq!(parsed.stylesheet.rules.len(), 1);
        assert_eq!(parsed.input.as_str(), source);
        let CssRule::Qualified(rule) = &parsed.stylesheet.rules[0] else {
            panic!("expected rule")
        };
        assert_eq!(rule.block.declarations.len(), 2, "{source:?}");
        let structural = rule.block.declarations[0]
            .value
            .iter()
            .filter(|value| {
                matches!(
                    value,
                    CssComponentValue::Function(_) | CssComponentValue::SimpleBlock(_)
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(structural.len(), 1, "{source:?}");
        match structural[0] {
            CssComponentValue::Function(_) => assert!(source.contains("f("), "{source:?}"),
            CssComponentValue::SimpleBlock(block) => {
                let expected_kind = if source.contains("[a b c]") {
                    super::CssBlockKind::Square
                } else {
                    super::CssBlockKind::Parenthesis
                };
                assert_eq!(block.kind, expected_kind, "{source:?}");
            }
            CssComponentValue::PreservedToken(_) => unreachable!(),
        }
        assert_eq!(
            rule.block.declarations[1]
                .name
                .resolve(&parsed.input)
                .as_deref(),
            Some("width")
        );
        assert!(rule.block.declarations[0].span.end <= rule.block.declarations[1].span.start);
        assert!(rule.block.declarations[1].span.end <= rule.block.span.end);
        assert!(!parsed.to_debug_snapshot().contains("token(eof)"));
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|d| d.kind == DiagnosticKind::LimitExceeded)
        );
    }
    let mut options = ParseOptions::stylesheet();
    options.limits.max_lexical_tokens = 0;
    let exhausted = parse_stylesheet_with_options("f([x])", &options);
    assert!(exhausted.stats.hit_limit);
    assert!(!exhausted.stats.had_invariant_violation);
    assert!(exhausted.stylesheet.rules.is_empty());
    assert!(!exhausted.to_debug_snapshot().contains("token(eof)"));
}

#[test]
fn stylesheet_parse_snapshot_is_stable() {
    let parse = parse_stylesheet_with_options(
        "div, #hero { color: red; font-size: 12px; }",
        &ParseOptions::stylesheet(),
    );

    assert_eq!(
        parse.to_debug_snapshot(),
        concat!(
            "version: 2\n",
            "stylesheet\n",
            "rule[0] qualified @0..43\n",
            "  prelude\n",
            "    - token(ident(\"div\")) @0..3\n",
            "    - token(comma) @3..4\n",
            "    - token(whitespace) @4..5\n",
            "    - token(hash(kind=id, value=\"hero\")) @5..10\n",
            "    - token(whitespace) @10..11\n",
            "  block @11..43\n",
            "    declaration[0] \"color\" @13..24\n",
            "      - token(whitespace) @19..20\n",
            "      - token(ident(\"red\")) @20..23\n",
            "    declaration[1] \"font-size\" @25..41\n",
            "      - token(whitespace) @35..36\n",
            "      - token(dimension(kind=integer, value=\"12\", unit=\"px\")) @36..40\n",
            "diagnostics\n",
            "stats\n",
            "  input_bytes: 43\n",
            "  rules_emitted: 1\n",
            "  declarations_emitted: 2\n",
            "  diagnostics_emitted: 0\n",
            "  hit_limit: false\n",
            "  had_invariant_violation: false\n",
        )
    );
}

#[test]
fn snapshot_contract_uses_stable_diagnostic_fields_only() {
    let parse = parse_declarations_with_options("color red;", &ParseOptions::style_attribute());
    let snapshot = parse.to_debug_snapshot();

    assert!(snapshot.contains("warning invalid-declaration @0"));
    assert!(!snapshot.contains("ignored declaration without `:` delimiter"));
}

#[test]
fn declaration_list_reports_invalid_entries_deterministically() {
    let parse = parse_declarations_with_options(
        "color: red; broken; : nope; width: 10px;",
        &ParseOptions::style_attribute(),
    );

    assert_eq!(parse.declarations.len(), 2);
    assert_eq!(parse.diagnostics.len(), 2);
    assert_eq!(
        parse.diagnostics[0].kind,
        DiagnosticKind::InvalidDeclaration
    );
    assert_eq!(
        parse.diagnostics[1].kind,
        DiagnosticKind::InvalidDeclaration
    );
}

#[test]
fn declaration_lists_do_not_split_on_semicolons_inside_strings() {
    let parse = parse_declarations_with_options(
        "content: \";\"; color: red;",
        &ParseOptions::style_attribute(),
    );

    assert_eq!(parse.declarations.len(), 2);
    assert_eq!(parse.declarations[0].name, "content");
    assert_eq!(parse.declarations[0].value, "\";\"");
    assert_eq!(parse.declarations[1].name, "color");
    assert_eq!(parse.declarations[1].value, "red");
}

#[test]
fn stylesheet_parsing_does_not_split_on_braces_inside_strings() {
    let parse = parse_stylesheet_with_options(
        "div { content: \"}\"; color: red; }",
        &ParseOptions::stylesheet(),
    );
    let compat = parse.to_compat_stylesheet();

    assert_eq!(parse.stylesheet.rules.len(), 1);
    assert_eq!(compat.rules.len(), 1);
    assert_eq!(compat.rules[0].declarations.len(), 2);
    assert_eq!(compat.rules[0].declarations[0].name, "content");
    assert_eq!(compat.rules[0].declarations[0].value, "\"}\"");
    assert_eq!(compat.rules[0].declarations[1].name, "color");
    assert_eq!(compat.rules[0].declarations[1].value, "red");
}

#[test]
fn compat_empty_id_and_class_selectors_are_rejected() {
    let parse = parse_stylesheet_with_options(
        "# { color: red; } . { color: blue; } div { color: green; }",
        &ParseOptions::stylesheet(),
    );
    let compat = parse.to_compat_stylesheet();

    assert_eq!(parse.stylesheet.rules.len(), 3);
    assert_eq!(compat.rules.len(), 1);
    assert_eq!(
        compat.rules[0].selectors,
        vec![CompatSelector::Type("div".to_string())]
    );
}

#[test]
fn structured_stylesheet_represents_at_rules_and_qualified_rules() {
    let parse = parse_stylesheet_with_options(
        "@media screen { color: red; } div { color: blue; }",
        &ParseOptions::stylesheet(),
    );

    assert_eq!(parse.stylesheet.rules.len(), 2);
    assert!(matches!(parse.stylesheet.rules[0], CssRule::At(_)));
    assert!(matches!(parse.stylesheet.rules[1], CssRule::Qualified(_)));
}

#[test]
fn stylesheet_limits_are_enforced() {
    let options = ParseOptions {
        limits: SyntaxLimits {
            max_rules: 1,
            ..SyntaxLimits::default()
        },
        ..ParseOptions::stylesheet()
    };
    let parse =
        parse_stylesheet_with_options("div { color: red; } span { color: blue; }", &options);

    assert_eq!(parse.stylesheet.rules.len(), 1);
    assert!(parse.stats.hit_limit);
    assert!(
        parse
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == DiagnosticKind::LimitExceeded)
    );
}

#[test]
fn tokenizer_token_limit_is_enforced() {
    let options = ParseOptions {
        limits: SyntaxLimits {
            max_lexical_tokens: 4,
            ..SyntaxLimits::default()
        },
        ..ParseOptions::stylesheet()
    };
    let tokenization = tokenize_str_with_options("a,b,c,d,e", &options);

    assert!(tokenization.stats.hit_limit);
    assert!(tokenization.tokens.len() <= 5);
    assert!(matches!(
        tokenization.tokens.last().map(|token| &token.kind),
        Some(super::CssTokenKind::Eof)
    ));
    assert!(
        tokenization
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == DiagnosticKind::LimitExceeded)
    );
}

#[test]
fn parser_component_nesting_limit_is_enforced() {
    let options = ParseOptions {
        limits: SyntaxLimits {
            max_component_nesting_depth: 1,
            ..SyntaxLimits::default()
        },
        ..ParseOptions::stylesheet()
    };
    let parse = parse_stylesheet_with_options(
        "div { color: calc(calc(calc(1px))); width: 10px; }",
        &options,
    );
    let compat = parse.to_compat_stylesheet();

    assert!(parse.stats.hit_limit);
    assert_eq!(parse.stylesheet.rules.len(), 1);
    assert_eq!(compat.rules.len(), 1);
    assert_eq!(compat.rules[0].declarations.len(), 2);
    assert!(
        parse
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == DiagnosticKind::LimitExceeded)
    );
}

#[test]
fn parser_component_container_limit_bounds_declaration_values() {
    let options = ParseOptions {
        limits: SyntaxLimits {
            max_component_values_per_container: 2,
            ..SyntaxLimits::default()
        },
        ..ParseOptions::stylesheet()
    };
    let parse =
        parse_stylesheet_with_options("div { color:red blue green; width:10px; }", &options);

    assert!(parse.stats.hit_limit);
    assert!(
        parse
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == DiagnosticKind::LimitExceeded)
    );
    let CssRule::Qualified(rule) = &parse.stylesheet.rules[0] else {
        panic!("expected qualified rule");
    };
    assert_eq!(rule.block.declarations.len(), 2);
    assert!(rule.block.declarations[0].value.len() <= 2);
    assert_eq!(
        rule.block.declarations[1]
            .name
            .resolve(&parse.input)
            .as_deref(),
        Some("width")
    );
}

#[test]
fn parser_selector_prelude_limit_recovers_at_rule_boundary() {
    let options = ParseOptions {
        limits: SyntaxLimits {
            max_selector_component_values: 2,
            ..SyntaxLimits::default()
        },
        ..ParseOptions::stylesheet()
    };
    let parse =
        parse_stylesheet_with_options("div span { color:red; } p { width:10px; }", &options);
    let compat = parse.to_compat_stylesheet();

    assert!(parse.stats.hit_limit);
    assert!(!parse.stats.had_invariant_violation);
    assert_eq!(parse.stylesheet.rules.len(), 1);
    assert_eq!(compat.rules.len(), 1);
    assert_eq!(
        compat.rules[0].selectors,
        vec![CompatSelector::Type("p".to_string())]
    );
    assert_eq!(compat.rules[0].declarations.len(), 1);
    assert_eq!(compat.rules[0].declarations[0].name, "width");
    assert!(
        parse
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == DiagnosticKind::LimitExceeded)
    );
}

#[test]
fn component_boundary_regressions_indexed_prelude_limit_recovers_later_rule() {
    let mut options = ParseOptions::stylesheet();
    options.limits.max_selector_component_values = 2;
    let source = "x,f([; }]) { color:red; } p { width:10px; }";
    let parsed = parse_stylesheet_with_options(source, &options);
    assert!(parsed.stats.hit_limit);
    assert!(!parsed.stats.had_invariant_violation);
    assert_eq!(parsed.stylesheet.rules.len(), 1);
    let CssRule::Qualified(rule) = &parsed.stylesheet.rules[0] else {
        panic!("expected later rule")
    };
    assert_eq!(rule.block.declarations.len(), 1);
    assert_eq!(
        rule.block.declarations[0]
            .name
            .resolve(&parsed.input)
            .as_deref(),
        Some("width")
    );
    assert_eq!(&source[rule.span.start..rule.span.end], "p { width:10px; }");
    assert!(
        parsed
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::LimitExceeded)
    );
}

#[test]
fn malformed_qualified_rule_recovers_at_semicolon_and_preserves_later_rule() {
    let parse =
        parse_stylesheet_with_options("div; span { color: blue; }", &ParseOptions::stylesheet());
    let compat = parse.to_compat_stylesheet();

    assert_eq!(parse.stylesheet.rules.len(), 1);
    assert_eq!(compat.rules.len(), 1);
    assert_eq!(
        compat.rules[0].selectors,
        vec![CompatSelector::Type("span".to_string())]
    );
    assert!(
        parse
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == DiagnosticKind::UnexpectedToken)
    );
}

#[test]
fn malformed_at_rule_recovers_at_right_brace_and_preserves_later_rule() {
    let parse = parse_stylesheet_with_options(
        "@media screen } span { color: blue; }",
        &ParseOptions::stylesheet(),
    );
    let compat = parse.to_compat_stylesheet();

    assert_eq!(parse.stylesheet.rules.len(), 2);
    assert!(matches!(parse.stylesheet.rules[0], CssRule::At(_)));
    assert_eq!(compat.rules.len(), 1);
    assert_eq!(
        compat.rules[0].selectors,
        vec![CompatSelector::Type("span".to_string())]
    );
    assert!(
        parse
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == DiagnosticKind::UnexpectedToken)
    );
}

#[test]
fn declaration_recovery_resyncs_at_next_declaration_start_without_semicolon() {
    let parse = parse_stylesheet_with_options(
        "div { color red width: 10px; height: 20px; }",
        &ParseOptions::stylesheet(),
    );
    let compat = parse.to_compat_stylesheet();

    assert_eq!(compat.rules.len(), 1);
    assert_eq!(compat.rules[0].declarations.len(), 2);
    assert_eq!(compat.rules[0].declarations[0].name, "width");
    assert_eq!(compat.rules[0].declarations[0].value, "10px");
    assert_eq!(compat.rules[0].declarations[1].name, "height");
    assert_eq!(compat.rules[0].declarations[1].value, "20px");
    assert!(
        parse
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == DiagnosticKind::InvalidDeclaration)
    );
}

#[test]
fn declaration_recovery_preserves_progress_after_invalid_at_rule_like_input() {
    let parse = parse_stylesheet_with_options(
        "div { @media x { } width: 1px; height: 2px; }",
        &ParseOptions::stylesheet(),
    );
    let compat = parse.to_compat_stylesheet();

    assert_eq!(compat.rules.len(), 1);
    assert_eq!(compat.rules[0].declarations.len(), 2);
    assert_eq!(compat.rules[0].declarations[0].name, "width");
    assert_eq!(compat.rules[0].declarations[0].value, "1px");
    assert_eq!(compat.rules[0].declarations[1].name, "height");
    assert_eq!(compat.rules[0].declarations[1].value, "2px");
    assert!(
        parse
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == DiagnosticKind::InvalidDeclaration)
    );
}

#[test]
fn compatibility_stylesheet_wrapper_is_only_a_projection_of_structured_parse_output() {
    let input = "div { color: red; }";
    let structured = parse_stylesheet_with_options(input, &ParseOptions::stylesheet());

    assert_eq!(parse_stylesheet(input), structured.to_compat_stylesheet());
}

#[test]
fn compatibility_declaration_wrapper_is_only_a_projection_of_structured_parse_output() {
    let input = "color: red; width: 10px;";
    let structured = parse_declarations_with_options(input, &ParseOptions::style_attribute());

    assert_eq!(parse_declarations(input), structured.declarations);
}

#[test]
fn aj8_parser_integrity_survives_diagnostic_suppression() {
    for collect in [false, true] {
        let mut options = ParseOptions::stylesheet();
        options.collect_diagnostics = collect;
        options.limits.max_diagnostics = 0;
        let mut stats = super::ParseStats::default();
        let mut diagnostics = Vec::new();
        super::push_diagnostic(
            &options,
            &mut diagnostics,
            &mut stats,
            super::DiagnosticSeverity::Error,
            DiagnosticKind::InvariantViolation,
            0,
            "controlled invariant",
        );
        assert!(stats.had_invariant_violation);
        assert!(!stats.hit_limit);
        assert!(diagnostics.is_empty());
        assert_eq!(stats.diagnostics_emitted, 1);
    }
}
