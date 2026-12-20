use super::super::{
    DiagnosticKind, DiagnosticSeverity, ParseOptions, ParseStats, StylesheetParse,
    SyntaxDiagnostic, append_diagnostics, push_diagnostic, tokenize_str_with_options,
};
use super::engine::{ParserInvariant, StylesheetParser};
use super::model::{CssStylesheet, StructuredDeclarationListParse, StructuredMediaPreludeParse};
use super::support::validate_token_stream_invariants;

#[cfg(test)]
thread_local! {
    static INJECT_INVALID_FUNCTION_BOUNDARY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
fn inject_boundary_fault_if_armed(parser: &mut StylesheetParser<'_>) {
    INJECT_INVALID_FUNCTION_BOUNDARY.with(|armed| {
        if armed.replace(false) {
            parser.invalidate_first_function_boundary_for_test();
        }
    });
}

pub(super) fn parse_stylesheet_structured(input: &str, options: &ParseOptions) -> StylesheetParse {
    parse_sheet(input, options, None, &mut Vec::new())
}

pub(crate) fn parse_model_stylesheet(
    input: &str,
    options: &ParseOptions,
    group: super::engine::GroupPredicate,
) -> (StylesheetParse, Vec<super::NestedSyntax>) {
    let mut children = Vec::new();
    let result = parse_sheet(input, options, Some(group), &mut children);
    if result.stats.had_invariant_violation || result.stats.hit_limit {
        children.clear();
    }
    (result, children)
}

fn parse_sheet(
    input: &str,
    options: &ParseOptions,
    group: Option<super::engine::GroupPredicate>,
    children: &mut Vec<super::NestedSyntax>,
) -> StylesheetParse {
    let tokenization = tokenize_str_with_options(input, options);
    let mut diagnostics = Vec::new();
    let mut stats = ParseStats {
        input_bytes: tokenization.stats.input_bytes,
        diagnostics_emitted: tokenization.stats.diagnostics_emitted,
        hit_limit: tokenization.stats.hit_limit,
        had_invariant_violation: tokenization.stats.had_invariant_violation,
        ..ParseStats::default()
    };
    append_diagnostics(options, &mut diagnostics, tokenization.diagnostics);

    let input = tokenization.input;
    #[allow(unused_mut)]
    let mut tokens = tokenization.tokens;
    #[cfg(test)]
    if crate::syntax::integrity_tests::take(crate::syntax::integrity_tests::Fault::ParserMissingEof)
    {
        tokens.pop();
    }
    if !validate_token_stream_invariants(options, &input, &tokens, 0, &mut diagnostics, &mut stats)
    {
        return StylesheetParse {
            input,
            stylesheet: CssStylesheet::default(),
            diagnostics,
            stats,
        };
    }

    let parsed = StylesheetParser::new(&input, &tokens, options, 0, &mut diagnostics, &mut stats)
        .and_then(|mut parser| {
            #[cfg(test)]
            inject_boundary_fault_if_armed(&mut parser);
            let sheet = parser.parse_stylesheet()?;
            if let Some(predicate) = group
                && !parser.limited()
            {
                parser.parse_groups(&sheet, predicate, children)?;
            }
            Ok(sheet)
        });
    let stylesheet = match parsed {
        Ok(stylesheet) => {
            stats.rules_emitted = stylesheet.rules.len();
            stylesheet
        }
        Err(error) => {
            record_invariant(
                options,
                &tokens,
                &input,
                0,
                &mut diagnostics,
                &mut stats,
                error,
            );
            stats.rules_emitted = 0;
            stats.declarations_emitted = 0;
            CssStylesheet::default()
        }
    };

    StylesheetParse {
        input,
        stylesheet,
        diagnostics,
        stats,
    }
}

pub(super) fn parse_media_prelude_structured(
    input: &str,
    options: &ParseOptions,
) -> StructuredMediaPreludeParse {
    let tokenization = tokenize_str_with_options(input, options);
    let mut diagnostics = Vec::new();
    let mut stats = ParseStats {
        input_bytes: tokenization.stats.input_bytes,
        diagnostics_emitted: tokenization.stats.diagnostics_emitted,
        hit_limit: tokenization.stats.hit_limit,
        had_invariant_violation: tokenization.stats.had_invariant_violation,
        ..ParseStats::default()
    };
    append_diagnostics(options, &mut diagnostics, tokenization.diagnostics);
    let input = tokenization.input;
    let tokens = tokenization.tokens;
    if !validate_token_stream_invariants(options, &input, &tokens, 0, &mut diagnostics, &mut stats)
    {
        return StructuredMediaPreludeParse {
            input,
            values: Vec::new(),
            diagnostics,
            stats,
        };
    }
    let parsed = StylesheetParser::new(&input, &tokens, options, 0, &mut diagnostics, &mut stats)
        .and_then(|mut parser| parser.parse_media_prelude());
    let values = match parsed {
        Ok(values) => values,
        Err(error) => {
            record_invariant(
                options,
                &tokens,
                &input,
                0,
                &mut diagnostics,
                &mut stats,
                error,
            );
            Vec::new()
        }
    };
    StructuredMediaPreludeParse {
        input,
        values,
        diagnostics,
        stats,
    }
}

pub(super) fn parse_declaration_list_structured(
    input: &str,
    base_offset: usize,
    options: &ParseOptions,
) -> StructuredDeclarationListParse {
    let tokenization = tokenize_str_with_options(input, options);
    let mut diagnostics = Vec::new();
    let mut stats = ParseStats {
        input_bytes: tokenization.stats.input_bytes,
        diagnostics_emitted: tokenization.stats.diagnostics_emitted,
        hit_limit: tokenization.stats.hit_limit,
        had_invariant_violation: tokenization.stats.had_invariant_violation,
        ..ParseStats::default()
    };
    append_offset_diagnostics(
        options,
        &mut diagnostics,
        tokenization.diagnostics,
        base_offset,
    );

    let input = tokenization.input;
    #[allow(unused_mut)]
    let mut tokens = tokenization.tokens;
    #[cfg(test)]
    if crate::syntax::integrity_tests::take(crate::syntax::integrity_tests::Fault::ParserMissingEof)
    {
        tokens.pop();
    }
    if !validate_token_stream_invariants(
        options,
        &input,
        &tokens,
        base_offset,
        &mut diagnostics,
        &mut stats,
    ) {
        return StructuredDeclarationListParse {
            input,
            declarations: Vec::new(),
            diagnostics,
            stats,
        };
    }

    let parsed = StylesheetParser::new(
        &input,
        &tokens,
        options,
        base_offset,
        &mut diagnostics,
        &mut stats,
    )
    .and_then(|mut parser| {
        #[cfg(test)]
        inject_boundary_fault_if_armed(&mut parser);
        let parent_span = input
            .span(0, input.len_bytes())
            .ok_or(ParserInvariant::InvalidSpan {
                start: 0,
                end: input.len_bytes(),
            })?;
        parser.parse_declaration_list(0, tokens.len() - 1, parent_span)
    });
    let declarations = match parsed {
        Ok(declarations) => {
            stats.declarations_emitted = declarations.len();
            declarations
        }
        Err(error) => {
            record_invariant(
                options,
                &tokens,
                &input,
                base_offset,
                &mut diagnostics,
                &mut stats,
                error,
            );
            stats.rules_emitted = 0;
            stats.declarations_emitted = 0;
            Vec::new()
        }
    };

    StructuredDeclarationListParse {
        input,
        declarations,
        diagnostics,
        stats,
    }
}

fn record_invariant(
    options: &ParseOptions,
    tokens: &[super::super::CssToken],
    input: &super::super::CssInput,
    base_offset: usize,
    diagnostics: &mut Vec<SyntaxDiagnostic>,
    stats: &mut ParseStats,
    error: ParserInvariant,
) {
    let offset = error.byte_offset(tokens, input.len_bytes());
    push_diagnostic(
        options,
        diagnostics,
        stats,
        DiagnosticSeverity::Error,
        DiagnosticKind::InvariantViolation,
        base_offset.saturating_add(offset),
        format!("parser invariant violated: {}", error.detail()),
    );
}

fn append_offset_diagnostics(
    options: &ParseOptions,
    diagnostics: &mut Vec<SyntaxDiagnostic>,
    incoming: Vec<SyntaxDiagnostic>,
    base_offset: usize,
) {
    if base_offset == 0 {
        append_diagnostics(options, diagnostics, incoming);
        return;
    }

    let adjusted = incoming
        .into_iter()
        .map(|mut diagnostic| {
            diagnostic.byte_offset = diagnostic.byte_offset.saturating_add(base_offset);
            diagnostic
        })
        .collect();
    append_diagnostics(options, diagnostics, adjusted);
}

#[cfg(test)]
mod component_boundary_entry_tests {
    use super::*;

    fn arm_fault() {
        INJECT_INVALID_FUNCTION_BOUNDARY.with(|armed| {
            assert!(!armed.replace(true), "test fault was already armed");
        });
    }

    #[test]
    fn component_boundary_entry_tests_discards_partial_output_for_typed_failure() {
        let stylesheet = "a{width:1px;} b{color:f(x)}";
        let declarations = "width:1px; color:f(x)";
        assert_eq!(
            parse_stylesheet_structured(stylesheet, &ParseOptions::stylesheet())
                .stylesheet
                .rules
                .len(),
            2
        );
        assert_eq!(
            parse_declaration_list_structured(declarations, 17, &ParseOptions::style_attribute())
                .declarations
                .len(),
            2
        );
        for mode in 0..3 {
            let mut options = ParseOptions::stylesheet();
            if mode == 1 {
                options.collect_diagnostics = false;
            } else if mode == 2 {
                options.limits.max_diagnostics = 0;
            }
            arm_fault();
            let parsed = parse_stylesheet_structured(stylesheet, &options);
            assert!(parsed.stylesheet.rules.is_empty());
            assert_eq!(
                (
                    parsed.stats.rules_emitted,
                    parsed.stats.declarations_emitted
                ),
                (0, 0)
            );
            assert!(parsed.stats.had_invariant_violation);
            assert_eq!(parsed.stats.diagnostics_emitted, 1);
            assert!(!parsed.stats.hit_limit);
            if mode == 0 {
                assert_eq!(parsed.diagnostics.len(), 1);
                let diagnostic = &parsed.diagnostics[0];
                assert_eq!(diagnostic.kind, DiagnosticKind::InvariantViolation);
                assert_eq!(diagnostic.byte_offset, stylesheet.find("f(").unwrap());
                assert!(diagnostic.message.contains("invalid token lookup"));
            } else {
                assert!(parsed.diagnostics.is_empty());
            }

            options.origin = super::super::super::CssParseOrigin::StyleAttribute;
            arm_fault();
            let parsed = parse_declaration_list_structured(declarations, 17, &options);
            assert!(parsed.declarations.is_empty());
            assert_eq!(
                (
                    parsed.stats.rules_emitted,
                    parsed.stats.declarations_emitted
                ),
                (0, 0)
            );
            assert!(parsed.stats.had_invariant_violation);
            assert_eq!(parsed.stats.diagnostics_emitted, 1);
            assert!(!parsed.stats.hit_limit);
            if mode == 0 {
                assert_eq!(parsed.diagnostics.len(), 1);
                let diagnostic = &parsed.diagnostics[0];
                assert_eq!(diagnostic.kind, DiagnosticKind::InvariantViolation);
                assert_eq!(
                    diagnostic.byte_offset,
                    17 + declarations.find("f(").unwrap()
                );
                assert!(diagnostic.message.contains("invalid token lookup"));
            } else {
                assert!(parsed.diagnostics.is_empty());
            }
        }
    }
}
