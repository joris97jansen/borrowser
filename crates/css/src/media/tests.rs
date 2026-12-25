use super::{
    MediaAxis, MediaComparison, MediaDiagnosticKind, MediaExpr, MediaFeature, MediaOrientation,
    MediaType, parse_media_query_list,
};
use crate::syntax::ParseOptions;

fn one(source: &str) -> MediaExpr {
    let parse = parse_media_query_list(source);
    assert_eq!(parse.list.members.len(), 1, "{source}");
    parse.list.members[0].expr.clone()
}

#[test]
fn simple_media_types_and_stable_debug_output() {
    assert_eq!(one("all"), MediaExpr::Type(MediaType::All));
    assert_eq!(one("screen"), MediaExpr::Type(MediaType::Screen));
    assert_eq!(one("print"), MediaExpr::Type(MediaType::Print));
    assert!(matches!(
        one("tv"),
        MediaExpr::Type(MediaType::Unrecognized(_))
    ));
    assert_eq!(
        parse_media_query_list("screen").to_debug_snapshot(),
        "version: 1\nmedia-query-list @0..6 incomplete=false\nmember[0] @0..6 screen\ndiagnostics-emitted: 0\n"
    );
}

#[test]
fn reserved_layer_type_recovers_before_valid_neighbor() {
    for source in ["layer, print", "not layer, print"] {
        let parse = parse_media_query_list(source);
        assert_eq!(parse.list.members.len(), 2, "{source}");
        assert_eq!(parse.list.members[0].expr, MediaExpr::InvalidNotAll);
        assert_eq!(
            parse.list.members[1].expr,
            MediaExpr::Type(MediaType::Print)
        );
        assert!(
            parse
                .list
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.kind == MediaDiagnosticKind::Malformed)
        );
    }
}

#[test]
fn width_comparison_operators_require_no_intervening_whitespace() {
    for form in [
        "(width < = 600px)",
        "(width > = 600px)",
        "(600px < = width)",
        "(600px > = width)",
        "(400px < = width <= 900px)",
        "(400px < width < = 900px)",
        "(900px > = width > 400px)",
        "(900px > width > = 400px)",
        "(width < /**/= 600px)",
    ] {
        let source = format!("{form}, print");
        let parse = parse_media_query_list(&source);
        assert_eq!(parse.list.members.len(), 2, "{source}");
        assert!(
            matches!(parse.list.members[0].expr, MediaExpr::Deferred(_)),
            "{source}"
        );
        assert_eq!(
            parse.list.members[1].expr,
            MediaExpr::Type(MediaType::Print)
        );
        assert!(
            parse
                .list
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.kind == MediaDiagnosticKind::Deferred)
        );
    }
    for form in [
        "(width <= 600px)",
        "(width >= 600px)",
        "(600px <= width)",
        "(600px >= width)",
        "(400px <= width <= 900px)",
        "(900px >= width >= 400px)",
        "(width </**/= 600px)",
    ] {
        assert!(matches!(one(form), MediaExpr::Feature(_)), "{form}");
    }
}

#[test]
fn width_height_and_numeric_boundaries_are_typed() {
    assert!(matches!(
        one("(width)"),
        MediaExpr::Feature(MediaFeature::Dimension {
            axis: MediaAxis::Width,
            comparison: None,
            value: None
        })
    ));
    assert!(matches!(
        one("(width: 600px)"),
        MediaExpr::Feature(MediaFeature::Dimension {
            axis: MediaAxis::Width,
            comparison: Some(MediaComparison::Equal),
            value: Some(_)
        })
    ));
    assert!(matches!(
        one("(min-width: 0)"),
        MediaExpr::Feature(MediaFeature::Dimension {
            axis: MediaAxis::Width,
            comparison: Some(MediaComparison::Minimum),
            value: Some(_)
        })
    ));
    assert!(matches!(
        one("(max-width: 900px)"),
        MediaExpr::Feature(MediaFeature::Dimension {
            axis: MediaAxis::Width,
            comparison: Some(MediaComparison::Maximum),
            value: Some(_)
        })
    ));
    assert!(matches!(
        one("(min-height: 480px)"),
        MediaExpr::Feature(MediaFeature::Dimension {
            axis: MediaAxis::Height,
            comparison: Some(MediaComparison::Minimum),
            value: Some(_)
        })
    ));
    assert!(matches!(
        one("(max-height: 1080px)"),
        MediaExpr::Feature(MediaFeature::Dimension {
            axis: MediaAxis::Height,
            comparison: Some(MediaComparison::Maximum),
            value: Some(_)
        })
    ));
    assert!(matches!(
        one("(width >= 600px)"),
        MediaExpr::Feature(MediaFeature::Dimension {
            comparison: Some(MediaComparison::GreaterEqual),
            ..
        })
    ));
    let MediaExpr::Feature(MediaFeature::WidthRange { lower, upper }) =
        one("(400px < width <= 900px)")
    else {
        panic!("typed width range")
    };
    assert_eq!(lower.length.value.value(), 400.0);
    assert!(!lower.inclusive);
    assert_eq!(upper.length.value.value(), 900.0);
    assert!(upper.inclusive);
    let MediaExpr::Feature(MediaFeature::WidthRange { lower, upper }) =
        one("(900px >= width > 400px)")
    else {
        panic!("reversed width range")
    };
    assert_eq!(lower.length.value.value(), 400.0);
    assert!(!lower.inclusive);
    assert_eq!(upper.length.value.value(), 900.0);
    assert!(upper.inclusive);
    assert!(matches!(
        one("(width = 600px)"),
        MediaExpr::Feature(MediaFeature::Dimension {
            comparison: Some(MediaComparison::Equal),
            value: Some(_),
            ..
        })
    ));
    for (source, expected) in [
        ("(600px < width)", MediaComparison::Greater),
        ("(600px <= width)", MediaComparison::GreaterEqual),
        ("(600px > width)", MediaComparison::Less),
        ("(600px >= width)", MediaComparison::LessEqual),
        ("(600px = width)", MediaComparison::Equal),
    ] {
        let MediaExpr::Feature(MediaFeature::Dimension {
            axis: MediaAxis::Width,
            comparison: Some(actual),
            value: Some(length),
        }) = one(source)
        else {
            panic!("typed reversed width comparison: {source}");
        };
        assert_eq!(actual, expected, "{source}");
        assert_eq!(length.value.value(), 600.0, "{source}");
    }
    for bad in ["(width: 1)", "(width: 1e309px)"] {
        assert_eq!(one(bad), MediaExpr::InvalidNotAll, "{bad}");
    }
    assert!(matches!(one("(width: 2em)"), MediaExpr::Deferred(_)));
    assert!(matches!(one("(height: 2vh)"), MediaExpr::Deferred(_)));
    assert!(matches!(
        one("(2em < width < 900px)"),
        MediaExpr::Deferred(_)
    ));
    assert!(matches!(one("(2em < width)"), MediaExpr::Deferred(_)));
    let bad = "screen or print";
    let parse = parse_media_query_list(bad);
    assert_eq!(
        parse.list.members[0].expr,
        MediaExpr::InvalidNotAll,
        "{bad}"
    );
    assert!(
        parse
            .list
            .diagnostics
            .iter()
            .any(|d| d.kind == MediaDiagnosticKind::Malformed),
        "{bad}"
    );
    assert!(matches!(one("(width) or (height)"), MediaExpr::Deferred(_)));
    assert!(matches!(
        one("screen and (width: 2em)"),
        MediaExpr::Deferred(_)
    ));
    for bad in [
        "(width) or",
        "(width) or print",
        "(width) or (height) and (color)",
        "(width: 2em) or print",
        "screen and (width: 2em) or print",
    ] {
        let parse = parse_media_query_list(bad);
        assert_eq!(
            parse.list.members[0].expr,
            MediaExpr::InvalidNotAll,
            "{bad}"
        );
        assert!(
            parse
                .list
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.kind == MediaDiagnosticKind::Malformed),
            "{bad}"
        );
    }
}

#[test]
fn orientation_ratio_resolution_and_color_are_typed() {
    assert!(matches!(
        one("(orientation: landscape)"),
        MediaExpr::Feature(MediaFeature::Orientation(MediaOrientation::Landscape))
    ));
    assert!(matches!(
        one("(aspect-ratio: 16/9)"),
        MediaExpr::Feature(MediaFeature::AspectRatio { .. })
    ));
    assert!(matches!(one("(aspect-ratio: 1.5)"), MediaExpr::Deferred(_)));
    for query in [
        "(resolution: 2dppx)",
        "(resolution: 192dpi)",
        "(resolution: 75dpcm)",
    ] {
        assert!(
            matches!(
                one(query),
                MediaExpr::Feature(MediaFeature::Resolution(Some(_)))
            ),
            "{query}"
        );
    }
    for query in [
        "(resolution: 0dppx)",
        "(resolution: 0dpi)",
        "(resolution: 0dpcm)",
    ] {
        assert!(
            matches!(
                one(query),
                MediaExpr::Feature(MediaFeature::Resolution(Some(value)))
                    if value.value.value() == 0.0
            ),
            "{query}"
        );
    }
    assert!(matches!(
        one("(color)"),
        MediaExpr::Feature(MediaFeature::Color(None))
    ));
    assert!(matches!(
        one("(color: 8)"),
        MediaExpr::Feature(MediaFeature::Color(Some(8)))
    ));
    assert!(matches!(one("(color: 4294967296)"), MediaExpr::Deferred(_)));
    assert!(matches!(one("(color: -1)"), MediaExpr::Deferred(_)));
    assert!(matches!(one("(color: 1.5)"), MediaExpr::InvalidNotAll));
}

#[test]
fn finite_negative_range_values_defer_without_losing_neighbors_or_negation() {
    for condition in [
        "(width: -1px)",
        "(height: -1px)",
        "(min-width: -1px)",
        "(max-width: -1px)",
        "(min-height: -1px)",
        "(max-height: -1px)",
        "(width: -1em)",
        "(height: -1vh)",
        "(width <= -1px)",
        "(-1px < width)",
        "(-1px < width < 900px)",
        "(400px > width > -1px)",
        "(-1em < width < 900px)",
        "(resolution: -1dppx)",
        "(resolution: -2dpi)",
        "(resolution: -3dpcm)",
        "(color: -1)",
        "(color: -4294967296)",
        "not (width: -1px)",
        "(not (resolution: -1dppx))",
        "not (color: -1)",
        "not screen and (min-width: -1px)",
    ] {
        let source = format!("{condition}, print");
        for cap in [0, 8] {
            let mut options = ParseOptions::stylesheet();
            options.limits.max_diagnostics = cap;
            let parse = super::parser::parse_media_query_list_with_options(&source, &options);
            assert_eq!(parse.list.members.len(), 2, "{source}");
            assert!(
                matches!(parse.list.members[0].expr, MediaExpr::Deferred(_)),
                "{source}"
            );
            assert_eq!(
                parse.list.members[1].expr,
                MediaExpr::Type(MediaType::Print)
            );
            assert!(parse.list.diagnostics_emitted > 0);
            if cap == 0 {
                assert!(parse.list.diagnostics.is_empty());
            } else {
                assert!(
                    parse
                        .list
                        .diagnostics
                        .iter()
                        .any(|d| d.kind == MediaDiagnosticKind::Deferred)
                );
            }
        }
    }
}

#[test]
fn infinite_resolution_defers_without_losing_negation_or_comma_neighbor() {
    for condition in [
        "(resolution: infinite)",
        "(resolution: InFiNiTe)",
        "(resolution: \\69nfinite)",
        "not (resolution: infinite)",
        "(not (resolution: infinite))",
    ] {
        let source = format!("{condition}, print");
        for cap in [0, 8] {
            let mut options = ParseOptions::stylesheet();
            options.limits.max_diagnostics = cap;
            let parse = super::parser::parse_media_query_list_with_options(&source, &options);
            assert_eq!(parse.list.members.len(), 2, "{source}");
            assert!(
                matches!(parse.list.members[0].expr, MediaExpr::Deferred(_)),
                "{source}"
            );
            assert_eq!(
                parse.input.slice(parse.list.members[0].span),
                Some(condition)
            );
            assert_eq!(
                parse.list.members[1].expr,
                MediaExpr::Type(MediaType::Print)
            );
            assert_eq!(parse.list.diagnostics_emitted, 1, "{source}");
            if cap == 0 {
                assert!(parse.list.diagnostics.is_empty());
            } else {
                assert_eq!(parse.list.diagnostics.len(), 1);
                assert_eq!(
                    parse.list.diagnostics[0].kind,
                    MediaDiagnosticKind::Deferred
                );
            }
        }
    }
    for condition in ["(resolution: infinity)", "(resolution: 1e309dpi)"] {
        let source = format!("{condition}, print");
        let parse = parse_media_query_list(&source);
        assert_eq!(parse.list.members.len(), 2, "{source}");
        assert_eq!(parse.list.members[0].expr, MediaExpr::InvalidNotAll);
        assert_eq!(
            parse.list.members[1].expr,
            MediaExpr::Type(MediaType::Print)
        );
        assert!(
            parse
                .list
                .diagnostics
                .iter()
                .any(|d| d.kind == MediaDiagnosticKind::Malformed)
        );
    }
}

#[test]
fn boolean_orientation_and_aspect_ratio_remain_valid_but_deferred() {
    for source in [
        "(orientation)",
        "(aspect-ratio)",
        "(not (orientation))",
        "(not (aspect-ratio))",
        "not screen and (orientation)",
        "screen and (aspect-ratio)",
    ] {
        let parse = parse_media_query_list(source);
        assert!(
            matches!(&parse.list.members[0].expr, MediaExpr::Deferred(_)),
            "{source}"
        );
        assert!(
            parse
                .list
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.kind == MediaDiagnosticKind::Deferred)
        );
    }
    for source in ["(orientation)", "(aspect-ratio)", "(not (orientation))"] {
        let list_source = format!("{source}, print");
        let mut options = ParseOptions::stylesheet();
        options.limits.max_diagnostics = 0;
        let parse = super::parser::parse_media_query_list_with_options(&list_source, &options);
        assert_eq!(parse.list.members.len(), 2, "{source}");
        assert!(matches!(
            &parse.list.members[0].expr,
            MediaExpr::Deferred(_)
        ));
        assert_eq!(
            parse.list.members[1].expr,
            MediaExpr::Type(MediaType::Print)
        );
        assert!(parse.list.diagnostics.is_empty());
        assert!(parse.list.diagnostics_emitted > 0);
    }
    for source in ["(orientation: sideways)", "(aspect-ratio: 16/foo)"] {
        let parse = parse_media_query_list(&format!("{source}, print"));
        assert_eq!(parse.list.members.len(), 2, "{source}");
        assert_eq!(parse.list.members[0].expr, MediaExpr::InvalidNotAll);
        assert_eq!(
            parse.list.members[1].expr,
            MediaExpr::Type(MediaType::Print)
        );
        assert!(
            parse
                .list
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.kind == MediaDiagnosticKind::Malformed)
        );
    }
}

#[test]
fn degenerate_aspect_ratio_defers_without_losing_negation_or_comma_neighbor() {
    for condition in [
        "(aspect-ratio: 16/0)",
        "(aspect-ratio: 0/0)",
        "not (aspect-ratio: 16/0)",
        "(not (aspect-ratio: 16/0))",
    ] {
        let source = format!("{condition}, print");
        for cap in [0, 8] {
            let mut options = ParseOptions::stylesheet();
            options.limits.max_diagnostics = cap;
            let parse = super::parser::parse_media_query_list_with_options(&source, &options);
            assert_eq!(parse.list.members.len(), 2, "{source}");
            assert!(
                matches!(parse.list.members[0].expr, MediaExpr::Deferred(_)),
                "{source}"
            );
            assert_eq!(
                parse.input.slice(parse.list.members[0].span),
                Some(condition)
            );
            assert_eq!(
                parse.list.members[1].expr,
                MediaExpr::Type(MediaType::Print)
            );
            assert_eq!(parse.list.diagnostics_emitted, 1, "{source}");
            if cap == 0 {
                assert!(parse.list.diagnostics.is_empty());
            } else {
                assert_eq!(parse.list.diagnostics.len(), 1);
                assert_eq!(
                    parse.list.diagnostics[0].kind,
                    MediaDiagnosticKind::Deferred
                );
            }
        }
    }
}

#[test]
fn not_only_and_comma_have_pinned_binding() {
    let expected = MediaExpr::Not(Box::new(MediaExpr::And(vec![
        MediaExpr::Type(MediaType::Screen),
        one("(min-width: 600px)"),
    ])));
    assert_eq!(one("not screen and (min-width: 600px)"), expected);
    assert!(matches!(one("only screen"), MediaExpr::Only(_)));
    let parse = parse_media_query_list("screen, print");
    assert_eq!(parse.list.members.len(), 2);
    assert_eq!(
        parse.list.members[0].expr,
        MediaExpr::Type(MediaType::Screen)
    );
    assert_eq!(
        parse.list.members[1].expr,
        MediaExpr::Type(MediaType::Print)
    );
}

#[test]
fn grouped_condition_not_and_ungrouped_failure() {
    assert!(matches!(
        one("(not (width: 10px)) and (orientation: landscape)"),
        MediaExpr::And(_)
    ));
    assert_eq!(
        one("not (width: 10px) and (orientation: landscape)"),
        MediaExpr::InvalidNotAll
    );
}

#[test]
fn nested_comma_defers_member_only_at_top_level_comma() {
    let parse = parse_media_query_list("screen and (width: 600px, bad), print");
    assert_eq!(parse.list.members.len(), 2);
    assert!(matches!(parse.list.members[0].expr, MediaExpr::Deferred(_)));
    assert_eq!(
        parse.list.members[1].expr,
        MediaExpr::Type(MediaType::Print)
    );
    assert!(
        parse
            .list
            .diagnostics
            .iter()
            .any(|d| d.kind == MediaDiagnosticKind::Deferred)
    );
    let empty = parse_media_query_list(" ");
    assert!(empty.list.members.is_empty());
    assert_eq!(
        empty.list.diagnostics[0].kind,
        MediaDiagnosticKind::EmptyList
    );
    assert_eq!(
        parse_media_query_list("(width:)").to_debug_snapshot(),
        "version: 1\nmedia-query-list @0..8 incomplete=false\nmember[0] @0..8 deferred@0..8\ndiagnostic[0] Deferred @0..8\ndiagnostics-emitted: 1\n"
    );
}

#[test]
fn malformed_media_members_recover_before_valid_neighbor() {
    for source in [
        "(vendor-feature: ]), print",
        "(width: 2quux), print",
        "(width: -1quux), print",
        "(height: 2quux), print",
        "(400px < width < 2quux), print",
        "(2em < width < 2quux), print",
        "(-1em < width < 2quux), print",
        "(2quux < width < 2em), print",
        "(2quux < width), print",
        "(resolution: -1quux), print",
        "(resolution: 1e309dpi), print",
        "(color: 1e309), print",
        "(color: 1.5), print",
    ] {
        let parse = parse_media_query_list(source);
        assert_eq!(parse.list.members.len(), 2, "{source}");
        assert_eq!(parse.list.members[0].expr, MediaExpr::InvalidNotAll);
        assert_eq!(
            parse.list.members[1].expr,
            MediaExpr::Type(MediaType::Print)
        );
        assert!(
            parse
                .list
                .diagnostics
                .iter()
                .any(
                    |diagnostic| diagnostic.kind == MediaDiagnosticKind::Malformed
                        && diagnostic.span == parse.list.members[0].span
                ),
            "{source}"
        );

        let mut options = ParseOptions::stylesheet();
        options.limits.max_diagnostics = 0;
        let capped = super::parser::parse_media_query_list_with_options(source, &options);
        assert_eq!(capped.list.members.len(), 2, "{source}");
        assert_eq!(capped.list.members[0].expr, MediaExpr::InvalidNotAll);
        assert_eq!(
            capped.list.members[1].expr,
            MediaExpr::Type(MediaType::Print)
        );
        assert!(capped.list.diagnostics.is_empty());
        assert!(capped.list.diagnostics_emitted > 0);
    }
    let large_color = parse_media_query_list("(color: 4294967296), print");
    assert_eq!(large_color.list.members.len(), 2);
    assert!(matches!(
        &large_color.list.members[0].expr,
        MediaExpr::Deferred(_)
    ));
    assert_eq!(
        large_color.list.members[1].expr,
        MediaExpr::Type(MediaType::Print)
    );
    assert!(
        large_color
            .list
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == MediaDiagnosticKind::Deferred)
    );
    assert!(matches!(
        one("(vendor-feature)"),
        MediaExpr::Feature(MediaFeature::Unknown { .. })
    ));
    assert!(matches!(
        one("(vendor-feature: value)"),
        MediaExpr::Feature(MediaFeature::Unknown { .. })
    ));
    assert!(matches!(one("opaque(value)"), MediaExpr::Deferred(_)));
}

#[test]
fn general_enclosed_parentheses_defer_and_preserve_comma_neighbors() {
    for form in [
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
        let source = format!("{form}, print");
        let parse = parse_media_query_list(&source);
        assert_eq!(parse.list.members.len(), 2, "{source}");
        assert!(matches!(parse.list.members[0].expr, MediaExpr::Deferred(_)));
        assert_eq!(parse.input.slice(parse.list.members[0].span), Some(form));
        assert_eq!(
            parse.list.members[1].expr,
            MediaExpr::Type(MediaType::Print)
        );
        assert_eq!(parse.list.diagnostics_emitted, 1);
        assert_eq!(parse.list.diagnostics.len(), 1);
        assert_eq!(
            parse.list.diagnostics[0].kind,
            MediaDiagnosticKind::Deferred
        );

        let mut options = ParseOptions::stylesheet();
        options.limits.max_diagnostics = 0;
        let capped = super::parser::parse_media_query_list_with_options(&source, &options);
        assert!(matches!(
            capped.list.members[0].expr,
            MediaExpr::Deferred(_)
        ));
        assert_eq!(
            capped.list.members[1].expr,
            MediaExpr::Type(MediaType::Print)
        );
        assert!(capped.list.diagnostics.is_empty());
        assert_eq!(capped.list.diagnostics_emitted, 1);
    }
}

#[test]
fn bad_lexical_token_recovers_member_with_capped_diagnostics() {
    let source = "(vendor-feature: \"bad\n), print";
    let parse = parse_media_query_list(source);
    assert_eq!(parse.list.members.len(), 2);
    assert_eq!(parse.list.members[0].expr, MediaExpr::InvalidNotAll);
    assert_eq!(
        parse.list.members[1].expr,
        MediaExpr::Type(MediaType::Print)
    );
    assert!(
        parse
            .list
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.kind == MediaDiagnosticKind::Malformed)
    );

    let mut options = ParseOptions::stylesheet();
    options.limits.max_diagnostics = 0;
    let capped = super::parser::parse_media_query_list_with_options(source, &options);
    assert_eq!(capped.list.members.len(), 2);
    assert_eq!(capped.list.members[0].expr, MediaExpr::InvalidNotAll);
    assert_eq!(
        capped.list.members[1].expr,
        MediaExpr::Type(MediaType::Print)
    );
    assert!(capped.list.diagnostics.is_empty());
    assert!(capped.list.diagnostics_emitted >= 2);
}

#[test]
fn unsupported_and_unknown_features_remain_distinct_under_negation() {
    for source in [
        "hover",
        "pointer",
        "prefers-color-scheme",
        "update",
        "scripting",
        "dynamic-range",
        "grid",
    ] {
        let query = format!("(not ({source}))");
        assert!(
            matches!(one(&query), MediaExpr::Not(inner) if matches!(*inner, MediaExpr::Feature(MediaFeature::Unsupported { .. }))),
            "{query}"
        );
    }
    assert!(
        matches!(one("(not (vendor-feature))"), MediaExpr::Not(inner) if matches!(*inner, MediaExpr::Feature(MediaFeature::Unknown { .. })))
    );
    assert!(matches!(
        one("(vendor-feature: width)"),
        MediaExpr::Feature(MediaFeature::Unknown { .. })
    ));
}

#[test]
fn empty_unknown_feature_value_remains_unknown_under_negation_and_preserves_neighbors() {
    for query in ["(vendor-feature:)", "(not (vendor-feature:))"] {
        let source = format!("{query}, print");
        let parse = parse_media_query_list(&source);
        assert_eq!(parse.list.members.len(), 2);
        assert_eq!(parse.input.slice(parse.list.members[0].span), Some(query));
        assert_eq!(
            parse.list.members[1].expr,
            MediaExpr::Type(MediaType::Print)
        );
        assert_eq!(parse.list.diagnostics_emitted, 1);
        assert_eq!(parse.list.diagnostics.len(), 1);
        assert_eq!(
            parse.list.diagnostics[0].kind,
            MediaDiagnosticKind::UnknownFeature
        );
        if query.starts_with("(not") {
            assert!(matches!(
                &parse.list.members[0].expr,
                MediaExpr::Not(inner)
                    if matches!(inner.as_ref(), MediaExpr::Feature(MediaFeature::Unknown { .. }))
            ));
        } else {
            assert!(matches!(
                &parse.list.members[0].expr,
                MediaExpr::Feature(MediaFeature::Unknown { .. })
            ));
        }
    }

    let mut options = ParseOptions::stylesheet();
    options.limits.max_diagnostics = 0;
    let parse = super::parser::parse_media_query_list_with_options(
        "(not (vendor-feature:)), print",
        &options,
    );
    assert!(matches!(&parse.list.members[0].expr, MediaExpr::Not(_)));
    assert_eq!(
        parse.list.members[1].expr,
        MediaExpr::Type(MediaType::Print)
    );
    assert!(parse.list.diagnostics.is_empty());
    assert_eq!(parse.list.diagnostics_emitted, 1);
}

#[test]
fn unclosed_and_limited_inputs_fail_closed_even_without_retained_diagnostics() {
    let parse = parse_media_query_list("(width: 10px");
    assert_eq!(parse.list.members[0].expr, MediaExpr::InvalidNotAll);
    let mut options = ParseOptions::stylesheet();
    options.limits.max_diagnostics = 0;
    let parse = super::parser::parse_media_query_list_with_options("(width: 10px", &options);
    assert_eq!(parse.list.members[0].expr, MediaExpr::InvalidNotAll);
    assert!(parse.list.diagnostics.is_empty());
    assert!(parse.list.diagnostics_emitted > 0);

    let source = "(width: calc(10px";
    let syntax = crate::syntax::parse_media_prelude_structured(source, &options);
    assert!(syntax.stats.diagnostics_emitted > 0);
    let parse = super::parser::parse_media_query_list_with_options(source, &options);
    assert!(parse.list.diagnostics.is_empty());
    assert_eq!(
        parse.list.diagnostics_emitted,
        syntax.stats.diagnostics_emitted + 1
    );

    options.limits.max_component_nesting_depth = 1;
    let parse = super::parser::parse_media_query_list_with_options("((width: 10px))", &options);
    assert!(parse.list.incomplete || parse.list.members[0].expr == MediaExpr::InvalidNotAll);

    options.limits.max_component_nesting_depth = 256;
    options.limits.max_component_values_per_container = 2;
    let parse = super::parser::parse_media_query_list_with_options("(width: 10px)", &options);
    assert!(parse.list.incomplete);
    assert_eq!(parse.list.members[0].expr, MediaExpr::InvalidNotAll);
}

#[test]
fn aq4_queries_preserve_logical_structure_and_recovery() {
    use super::{MediaEnvironment, MediaReason, MediaResult::*, MediaTarget};
    let screen = MediaEnvironment::new(
        MediaTarget::Screen,
        Some((640.0, 480.0)),
        Some(1.5),
        Some(8),
    );
    let print = MediaEnvironment::new(MediaTarget::Print, None, None, None);
    for (source, on_screen, on_paper) in [
        ("", True, True),
        ("all", True, True),
        ("only screen", True, False),
        ("print", False, True),
        ("tv", False, False),
        ("not tv", True, True),
        ("not print and (vendor-feature)", True, Unknown),
        ("not screen and (vendor-feature)", Unknown, True),
        ("not print and (width: 2em)", Unknown, Unknown),
        ("not (hover)", Unknown, Unknown),
        ("(not (min-width: 641px))", True, Unknown),
        ("(width: 5bad), screen", True, False),
        ("print, (hover), screen", True, True),
        ("not (orientation: sideways)", False, False),
        ("not (color)", False, Unknown),
        ("not (resolution)", False, Unknown),
    ] {
        let list = parse_media_query_list(source).list;
        assert_eq!(list.evaluate(screen).unwrap().result, on_screen, "{source}");
        assert_eq!(list.evaluate(print).unwrap().result, on_paper, "{source}");
        assert_eq!(
            list.evaluate(None).unwrap().reason,
            Some(MediaReason::Unestablished)
        );
    }
    for (source, reason) in [
        ("(hover)", MediaReason::UnsupportedFeature),
        ("(vendor-feature)", MediaReason::UnknownFeature),
        ("(width:2em)", MediaReason::Deferred),
        ("(color:1.5)", MediaReason::Invalid),
        ("(height)", MediaReason::MissingSize),
        ("(resolution)", MediaReason::MissingResolution),
        ("(color)", MediaReason::MissingColor),
        ("tv", MediaReason::UnrecognizedType),
    ] {
        assert_eq!(
            parse_media_query_list(source)
                .list
                .evaluate(print)
                .unwrap()
                .reason,
            Some(reason),
            "{source}"
        );
    }
}

#[test]
fn aq4_numeric_features_use_applicable_facts_and_exact_boundaries() {
    use super::{MediaEnvironment, MediaResult::*, MediaTarget};
    let screen = |w, h, bits| {
        MediaEnvironment::new(MediaTarget::Screen, Some((w, h)), Some(1.5), Some(bits))
    };
    let standard = screen(640.0, 480.0, 8);
    let eval = |source: &str, facts| {
        parse_media_query_list(source)
            .list
            .evaluate(facts)
            .unwrap()
            .result
    };
    for source in [
        "(width)",
        "(height)",
        "(height:480px)",
        "(width:640px)",
        "(min-height:480px)",
        "(max-height:480px)",
        "(min-width:640px)",
        "(max-width:640px)",
        "(640px <= width)",
        "(width >= 640px)",
        "(641px > width >= 640px)",
        "(639px < width <= 640px)",
        "(orientation:landscape)",
        "(aspect-ratio:4/3)",
        "(color)",
        "(color:8)",
        "(resolution)",
        "(resolution:1.5dppx)",
        "(resolution:144dpi)",
    ] {
        assert_eq!(eval(source, standard), True, "{source}");
    }
    for source in [
        "(width < 640px)",
        "(640px < width)",
        "(640px < width < 800px)",
        "(639px <= width < 640px)",
        "(min-height:481px)",
        "(max-height:479px)",
        "(color:65536)",
        "(resolution:0dpi)",
        "(resolution:144dpcm)",
        "(aspect-ratio:1/1)",
    ] {
        assert_eq!(eval(source, standard), False, "{source}");
    }
    let dpcm = format!("(resolution:{}dpcm)", 144.0_f64 / 2.54);
    assert_eq!(eval(&dpcm, standard), True);
    for (w, minimum, maximum) in [
        (639.875, False, True),
        (640.0, True, True),
        (640.125, True, False),
    ] {
        let facts = screen(w, 480.0, 8);
        assert_eq!(eval("(min-width:640px)", facts), minimum);
        assert_eq!(eval("(max-width:640px)", facts), maximum);
    }
    let zero = screen(-0.0, 0.0, 0);
    for source in ["(color)", "(width)", "(height)"] {
        assert_eq!(eval(source, zero), False);
    }
    for source in ["(width:0)", "(color:0)", "(orientation:portrait)"] {
        assert_eq!(eval(source, zero), True);
    }
    assert_eq!(eval("not (aspect-ratio:0/1)", zero), Unknown);
    assert_eq!(eval("(aspect-ratio:0/1)", screen(0.0, 1.0, 1)), True);
    assert_eq!(
        eval("(aspect-ratio:1e-300/1e300)", screen(0.0, 1.0, 1)),
        False
    );
    assert_eq!(
        eval("(aspect-ratio:1e300/1e-300)", screen(1.0, 0.0, 1)),
        False
    );
    assert_eq!(
        eval("(aspect-ratio:1e308/1e308)", screen(1.0, 1.0, 1)),
        True
    );
    assert_eq!(eval("(color:65535)", screen(1.0, 1.0, u16::MAX)), True);
    assert_eq!(eval("(color:1)", screen(1.0, 1.0, 1)), True);
    assert!(screen(f32::NAN, 0.0, 0).is_none());
    assert!(MediaEnvironment::new(MediaTarget::Screen, None, Some(0.0), None).is_none());
}

#[test]
fn aq4_incomplete_lists_fail_even_with_no_diagnostics_or_an_early_match() {
    let facts = super::MediaEnvironment::new(super::MediaTarget::Screen, None, None, None);
    let mut options = ParseOptions::stylesheet();
    options.limits.max_diagnostics = 0;
    let source = "screen,print";
    let syntax = crate::syntax::parse_media_prelude_structured(source, &options);
    options.limits.max_component_values_per_container = 1;
    let mut list = super::parser::parse_attached(
        &syntax.input,
        &syntax.values,
        &options,
        false,
        syntax.input.span(0, source.len()).unwrap(),
    );
    assert!(list.incomplete);
    assert!(list.diagnostics.is_empty());
    assert!(
        list.members
            .first()
            .is_some_and(|m| m.expr == MediaExpr::Type(MediaType::Screen))
    );
    assert_eq!(
        list.evaluate(facts),
        Err(super::MediaEvaluationError::Incomplete)
    );
    list.members.clear();
    assert_eq!(
        list.evaluate(facts),
        Err(super::MediaEvaluationError::Incomplete)
    );
}

#[test]
fn aq7_source_size_uses_ordered_conditions_and_viewport_default() {
    use super::{SourceSizeBasis, evaluate_source_size};
    for (width, expected, basis) in [
        (640.0, 320.0, SourceSizeBasis::Arm(2)),
        (320.0, 320.0, SourceSizeBasis::ViewportDefault),
    ] {
        let facts = super::MediaEnvironment::new(
            super::MediaTarget::Screen,
            Some((width, 480.0)),
            Some(1.0),
            None,
        );
        let size = evaluate_source_size(
            "screen 4px, calc(1px, 2px), (min-width: 640px) 50vw, 0px",
            facts,
            &mut 100,
        )
        .unwrap();
        assert_eq!((size.css_px, size.basis), (Some(expected), basis));
    }
    assert_eq!(
        evaluate_source_size("1px, (width: 2px) 2px", None, &mut 1),
        Err(super::MediaEvaluationError::WorkLimit),
    );
}

#[test]
fn aq7_source_size_rejects_unrepresentable_lengths_and_uses_matching_axes() {
    use super::{MediaEnvironment, MediaTarget, SourceSizeBasis, evaluate_source_size};
    let screen = MediaEnvironment::new(MediaTarget::Screen, Some((800., 400.)), Some(2.), None);
    for (input, css_px, basis) in [
        ("", Some(800.), SourceSizeBasis::ViewportDefault),
        (
            "0px, 1e999px, -1vh, 12px",
            Some(12.),
            SourceSizeBasis::Arm(3),
        ),
        (
            "(orientation: landscape) 10vh, 1px",
            Some(40.),
            SourceSizeBasis::Arm(0),
        ),
        (
            "not (unknown-feature) 1px, 10vmin, 2px",
            Some(40.),
            SourceSizeBasis::Arm(1),
        ),
        (
            "10vmax, (min-width: 1px) 2px",
            Some(80.),
            SourceSizeBasis::Arm(0),
        ),
        (
            "auto, 50%, 1em",
            Some(800.),
            SourceSizeBasis::ViewportDefault,
        ),
    ] {
        let size = evaluate_source_size(input, screen, &mut 1_000).unwrap();
        assert_eq!((size.css_px, size.basis), (css_px, basis), "{input}");
    }
    let print = MediaEnvironment::new(MediaTarget::Print, Some((800., 400.)), None, None);
    let absolute = evaluate_source_size("50vw, (min-width: 500px) 12px", print, &mut 100).unwrap();
    assert_eq!(
        (absolute.css_px, absolute.basis),
        (Some(12.), SourceSizeBasis::Arm(1))
    );
    let unavailable = evaluate_source_size("50vw", print, &mut 100).unwrap();
    assert_eq!(
        (unavailable.css_px, unavailable.basis),
        (None, SourceSizeBasis::UnavailableViewport)
    );
    let zero = MediaEnvironment::new(MediaTarget::Screen, Some((0., 0.)), Some(1.), None);
    let size = evaluate_source_size("0px, 50vw", zero, &mut 100).unwrap();
    assert_eq!(
        (size.css_px, size.basis),
        (None, SourceSizeBasis::ZeroViewport)
    );
}

#[test]
fn aq7_standalone_not_preserves_existing_query_depth_accounting() {
    let mut options = ParseOptions::stylesheet();
    options.limits.max_component_nesting_depth = 2;
    let parse = super::parse_media_query_list_with_options("not (width: 1px)", &options);
    assert!(!parse.list.incomplete);
    assert!(matches!(parse.list.members[0].expr, MediaExpr::Not(_)));
    let screen =
        super::MediaEnvironment::new(super::MediaTarget::Screen, Some((2., 2.)), None, None);
    assert!(parse.list.evaluate(screen).unwrap().matches());
}

#[test]
fn aq7_source_size_distinguishes_skipped_arm_reasons() {
    use super::{
        MediaEnvironment, MediaTarget, SourceSizeBasis, SourceSizeSkips, evaluate_source_size,
    };
    let screen = MediaEnvironment::new(MediaTarget::Screen, Some((640., 480.)), None, None);
    let list = ", auto, (unknown-feature) 1px, (min-width: 700px) 2px, 0px, -1px, 4px, 0px";
    let size = evaluate_source_size(list, screen, &mut 1_000).unwrap();
    assert_eq!(
        (size.css_px, size.basis),
        (Some(4.), SourceSizeBasis::Arm(6))
    );
    assert_eq!(
        size.skipped,
        SourceSizeSkips {
            malformed: 1,
            unsupported: 1,
            unknown_condition: 1,
            nonmatching_condition: 1,
            zero_length: 1,
            invalid_length: 1,
        }
    );
}
