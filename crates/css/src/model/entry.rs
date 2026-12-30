use super::{
    AtRule, AtRuleBlock, Declaration, DeclarationBlock, DeclarationListParse, DeclarationValue,
    ImportantAnnotation, PreservedBlock, PreservedComponentList, PropertyName, PropertyNameKind,
    Rule, StyleRule, Stylesheet, StylesheetParse, ValueBlock, ValueComponent, ValueFunction,
    ValueSymbol, ValueText, ValueToken,
};
use crate::media;
use crate::selectors::{
    SelectorDiagnosticClass, SelectorDiagnosticLevel, parse_selector_list_with_limits,
};
use crate::syntax::{
    self, CssComponentValue, CssInput, CssParseOrigin, CssRule, CssToken, CssTokenKind,
    CssTokenText, DiagnosticKind, DiagnosticSeverity, ParseOptions, ParseStats, SyntaxDiagnostic,
};

/// Parse a stylesheet directly into the engine-facing rule model using default
/// stylesheet parse options.
pub fn parse_stylesheet(input: &str) -> Stylesheet {
    parse_stylesheet_with_options(input, &ParseOptions::stylesheet()).stylesheet
}

/// Parse a stylesheet into the engine-facing rule model.
///
/// The model is constructed from structured syntax-layer output. This entry
/// point does not use compatibility adapters or raw-string reparsing.
pub fn parse_stylesheet_with_options(input: &str, options: &ParseOptions) -> StylesheetParse {
    #[allow(unused_mut)]
    let (mut parse, children) = syntax::parse_model_stylesheet(input, options, |input, name| {
        name.resolve(input)
            .and_then(|raw| syntax::escape::decode(&raw, false))
            .is_some_and(|decoded| decoded.eq_ignore_ascii_case("media"))
    });
    #[cfg(test)]
    if crate::syntax::integrity_tests::take(crate::syntax::integrity_tests::Fault::ModelSelector)
        && let Some(CssRule::Qualified(rule)) = parse.stylesheet.rules.first_mut()
        && let Some(CssComponentValue::PreservedToken(token)) = rule.prelude.first_mut()
    {
        token.kind = CssTokenKind::Ident(CssTokenText::Owned(String::new()));
    }
    #[cfg(test)]
    if crate::syntax::integrity_tests::take(crate::syntax::integrity_tests::Fault::ModelAtRuleName)
        && let Some(CssRule::At(rule)) = parse.stylesheet.rules.first_mut()
    {
        let foreign = CssInput::from("x");
        rule.name = CssTokenText::Span(foreign.span(0, 1).expect("foreign test input"));
    }
    let mut diagnostics = parse.diagnostics;
    let mut stats = parse.stats;
    let mut options = options.clone();
    let mut stylesheet = build_stylesheet(
        &parse.input,
        &parse.stylesheet,
        options.origin,
        &mut options,
        &mut diagnostics,
        &mut stats,
    );

    for (index, child) in children.into_iter().enumerate() {
        let Some(Rule::At(root)) = stylesheet.rules.get_mut(child.root) else {
            stats.had_invariant_violation = true;
            break;
        };
        let distance = match child.parent {
            None => root.children.len().checked_add(1),
            Some(parent) => index
                .checked_sub(parent)
                .filter(|&n| n > 0 && n <= root.children.len()),
        };
        let Some(parent_distance) = distance else {
            stats.had_invariant_violation = true;
            break;
        };
        if root.children.try_reserve(1).is_err() {
            stats.hit_limit = true;
            break;
        }
        let rule = build_rule(
            &parse.input,
            &child.rule,
            true,
            &mut options,
            &mut diagnostics,
            &mut stats,
        );
        root.children.push(super::ConditionalChild {
            parent_distance,
            rule,
        });
    }

    // A later semantic pass can discover an incomplete source after an
    // earlier top-level page was parsed. Preserve only its authored syntax.
    if stats.hit_limit || stats.had_invariant_violation {
        for rule in &mut stylesheet.rules {
            if let Rule::At(rule) = rule
                && let Some(page @ super::PageRule::Parsed(_)) = rule.page.as_deref_mut()
            {
                *page = super::PageRule::Deferred(super::PageRuleReason::IncompleteSource);
            }
        }
    }

    StylesheetParse {
        input: parse.input,
        stylesheet,
        diagnostics,
        stats,
    }
}

pub(crate) fn parse_declaration_list_with_options(
    input: &str,
    options: &ParseOptions,
) -> DeclarationListParse {
    let syntax::StructuredDeclarationListParse {
        input,
        declarations,
        diagnostics,
        stats,
    } = syntax::parse_declaration_list_structured(input, 0, options);
    let declarations = declarations
        .iter()
        .map(|declaration| build_declaration(&input, declaration))
        .collect();

    DeclarationListParse {
        input,
        declarations,
        diagnostics,
        stats,
    }
}

fn build_stylesheet(
    input: &CssInput,
    stylesheet: &syntax::CssStylesheet,
    origin: CssParseOrigin,
    options: &mut ParseOptions,
    diagnostics: &mut Vec<SyntaxDiagnostic>,
    stats: &mut ParseStats,
) -> Stylesheet {
    Stylesheet {
        origin,
        span: input.span(0, input.len_bytes()),
        rules: stylesheet
            .rules
            .iter()
            .map(|rule| build_rule(input, rule, false, options, diagnostics, stats))
            .collect(),
    }
}

fn build_rule(
    input: &CssInput,
    rule: &CssRule,
    conditional: bool,
    options: &mut ParseOptions,
    diagnostics: &mut Vec<SyntaxDiagnostic>,
    stats: &mut ParseStats,
) -> Rule {
    match rule {
        CssRule::Qualified(rule) => {
            let selectors = parse_selector_list_with_limits(input, &rule.prelude, &options.limits);
            append_selector_diagnostic(&selectors, rule.span, options, diagnostics, stats);

            Rule::Style(StyleRule {
                span: rule.span,
                selectors,
                declarations: build_declaration_block(input, &rule.block),
            })
        }
        CssRule::At(rule) => {
            let name = canonical_name(input, &rule.name, stats);
            let prelude_span = component_list_span(&rule.prelude);
            let media = (name.as_deref() == Some("media")).then(|| {
                let mut query_options = options.clone();
                query_options.limits.max_diagnostics = options
                    .limits
                    .max_diagnostics
                    .saturating_sub(diagnostics.len());
                let list = media::parser::parse_attached(
                    input,
                    &rule.prelude,
                    &query_options,
                    stats.hit_limit || stats.had_invariant_violation,
                    prelude_span.unwrap_or_else(|| {
                        // An empty prelude has a location but no query text. In
                        // particular, its span must not include the group body.
                        let at = rule.block.as_ref().map_or(rule.span.end, |b| b.span.start);
                        syntax::CssSpan {
                            start: at,
                            end: at,
                            ..rule.span
                        }
                    }),
                );
                options.limits.max_diagnostics = options
                    .limits
                    .max_diagnostics
                    .saturating_sub(list.diagnostics.len());
                list
            });
            if media.as_ref().is_some_and(|list| list.incomplete) {
                stats.hit_limit = true;
            }
            let page = (name.as_deref() == Some("page")).then(|| {
                Box::new(super::page::parse(
                    input,
                    rule,
                    conditional,
                    stats.hit_limit || stats.had_invariant_violation,
                    options.limits.max_declarations_per_rule,
                ))
            });
            Rule::At(AtRule {
                span: rule.span,
                name,
                prelude: PreservedComponentList {
                    span: prelude_span,
                    values: rule.prelude.clone(),
                },
                block: rule.block.as_ref().map(|block| {
                    AtRuleBlock::Preserved(PreservedBlock {
                        span: block.span,
                        kind: block.kind,
                        values: block.value.clone(),
                    })
                }),
                media,
                page,
                children: Vec::new(),
            })
        }
    }
}

fn append_selector_diagnostic(
    selectors: &crate::selectors::SelectorListParseResult,
    rule_span: crate::syntax::CssSpan,
    options: &ParseOptions,
    diagnostics: &mut Vec<SyntaxDiagnostic>,
    stats: &mut ParseStats,
) {
    let Some(diagnostic) = selectors.diagnostic() else {
        return;
    };

    stats.had_invariant_violation |=
        diagnostic.class() == SelectorDiagnosticClass::InvariantViolation;
    stats.diagnostics_emitted = stats.diagnostics_emitted.saturating_add(1);
    if diagnostic.class() == SelectorDiagnosticClass::LimitExceeded {
        stats.hit_limit = true;
    }

    if !options.collect_diagnostics || diagnostics.len() >= options.limits.max_diagnostics {
        return;
    }

    let kind = match diagnostic.class() {
        SelectorDiagnosticClass::EmptySelectorList => DiagnosticKind::EmptySelectorList,
        SelectorDiagnosticClass::InvalidSelector => DiagnosticKind::InvalidSelector,
        SelectorDiagnosticClass::UnsupportedSelector => DiagnosticKind::UnsupportedSelector,
        SelectorDiagnosticClass::InvariantViolation => DiagnosticKind::InvariantViolation,
        SelectorDiagnosticClass::LimitExceeded => DiagnosticKind::LimitExceeded,
    };
    let severity = match diagnostic.level() {
        SelectorDiagnosticLevel::Warning => DiagnosticSeverity::Warning,
        SelectorDiagnosticLevel::Error => DiagnosticSeverity::Error,
    };
    let byte_offset = diagnostic.span().unwrap_or(rule_span).start;

    diagnostics.push(SyntaxDiagnostic {
        severity,
        kind,
        byte_offset,
        message: diagnostic.stable_message(),
    });
}

fn canonical_name(input: &CssInput, text: &CssTokenText, stats: &mut ParseStats) -> Option<String> {
    let name = text
        .resolve(input)
        .and_then(|raw| syntax::escape::decode(&raw, false));
    if name.is_none() {
        stats.had_invariant_violation = true;
    }
    name.map(|mut name| {
        name.make_ascii_lowercase();
        name
    })
}

fn build_declaration_block(
    input: &CssInput,
    block: &syntax::CssDeclarationBlock,
) -> DeclarationBlock {
    DeclarationBlock {
        span: block.span,
        declarations: block
            .declarations
            .iter()
            .map(|declaration| build_declaration(input, declaration))
            .collect(),
    }
}

fn build_declaration(input: &CssInput, declaration: &syntax::CssDeclaration) -> Declaration {
    let (value_values, important) =
        split_important_annotation(input, &declaration.value, matches_raw_important);

    Declaration {
        span: declaration.span,
        name: build_property_name(input, &declaration.name),
        value: DeclarationValue {
            span: declaration_value_span(declaration.value_span, value_values),
            components: build_value_components(input, value_values),
        },
        important,
    }
}

fn build_property_name(input: &CssInput, text: &CssTokenText) -> PropertyName {
    let span = token_text_span(text);

    match text.resolve(input).map(|text| text.into_owned()) {
        Some(name) if name.starts_with("--") => PropertyName {
            span,
            kind: PropertyNameKind::Custom,
            text: Some(name),
        },
        Some(name) => PropertyName {
            span,
            kind: PropertyNameKind::Standard,
            text: Some(name.to_ascii_lowercase()),
        },
        None => PropertyName {
            span,
            kind: PropertyNameKind::Invalid,
            text: None,
        },
    }
}

fn token_text_span(text: &CssTokenText) -> Option<crate::syntax::CssSpan> {
    match text {
        CssTokenText::Span(span) => Some(*span),
        CssTokenText::Owned(_) => None,
    }
}

pub(super) fn split_important_annotation<'a>(
    input: &CssInput,
    values: &'a [CssComponentValue],
    matches_important: impl FnOnce(&str) -> bool,
) -> (&'a [CssComponentValue], Option<ImportantAnnotation>) {
    let Some(important_index) = last_non_trivia_index(values) else {
        return (values, None);
    };
    let CssComponentValue::PreservedToken(token) = &values[important_index] else {
        return (values, None);
    };
    let CssTokenKind::Ident(text) = &token.kind else {
        return (values, None);
    };
    if !text
        .resolve(input)
        .is_some_and(|name| matches_important(&name))
    {
        return (values, None);
    }
    let important_span = token.span;

    let Some(bang_index) = last_non_trivia_index(&values[..important_index]) else {
        return (values, None);
    };
    if !is_bang_delim(&values[bang_index]) {
        return (values, None);
    }
    let bang_span = component_value_span(&values[bang_index]);

    if bang_span.input_id != important_span.input_id || important_span.end < bang_span.start {
        return (values, None);
    }

    let Some(span) =
        crate::syntax::CssSpan::new(bang_span.input_id, bang_span.start, important_span.end)
    else {
        return (values, None);
    };

    (&values[..bang_index], Some(ImportantAnnotation { span }))
}

fn declaration_value_span(
    original_value_span: crate::syntax::CssSpan,
    values: &[CssComponentValue],
) -> crate::syntax::CssSpan {
    component_list_span(values).unwrap_or_else(|| {
        crate::syntax::CssSpan::new(
            original_value_span.input_id,
            original_value_span.start,
            original_value_span.start,
        )
        .unwrap_or(original_value_span)
    })
}

pub(crate) fn build_value_components(
    input: &CssInput,
    values: &[CssComponentValue],
) -> Vec<ValueComponent> {
    values
        .iter()
        .filter_map(|value| build_value_component(input, value))
        .collect()
}

fn build_value_component(input: &CssInput, value: &CssComponentValue) -> Option<ValueComponent> {
    match value {
        CssComponentValue::PreservedToken(token) => {
            build_value_token(input, token).map(ValueComponent::Token)
        }
        CssComponentValue::SimpleBlock(block) => Some(ValueComponent::SimpleBlock(ValueBlock {
            span: block.span,
            kind: block.kind,
            components: build_value_components(input, &block.value),
        })),
        CssComponentValue::Function(function) => Some(ValueComponent::Function(ValueFunction {
            span: function.span,
            name: build_value_text(input, &function.name),
            components: build_value_components(input, &function.value),
        })),
    }
}

fn build_value_token(input: &CssInput, token: &CssToken) -> Option<ValueToken> {
    Some(match &token.kind {
        CssTokenKind::Whitespace => ValueToken::Whitespace { span: token.span },
        CssTokenKind::Comment(text) => ValueToken::Comment {
            span: token.span,
            text: build_value_text(input, text),
        },
        CssTokenKind::Ident(text) => ValueToken::Ident {
            span: token.span,
            text: build_value_text(input, text),
        },
        // Structured declaration values should never contain raw function
        // tokens; the syntax layer is expected to wrap them as
        // `CssComponentValue::Function`. If invariant recovery still surfaces a
        // raw function token here, normalize it into a plain ident-shaped token
        // so model conversion stays deterministic and non-panicking.
        CssTokenKind::Function(text) => ValueToken::Ident {
            span: token.span,
            text: build_value_text(input, text),
        },
        CssTokenKind::AtKeyword(text) => ValueToken::AtKeyword {
            span: token.span,
            text: build_value_text(input, text),
        },
        CssTokenKind::Hash { value, kind } => ValueToken::Hash {
            span: token.span,
            kind: *kind,
            text: build_value_text(input, value),
        },
        CssTokenKind::String(text) => ValueToken::String {
            span: token.span,
            text: build_value_text(input, text),
        },
        CssTokenKind::BadString => ValueToken::BadString { span: token.span },
        CssTokenKind::Url(text) => ValueToken::Url {
            span: token.span,
            text: build_value_text(input, text),
        },
        CssTokenKind::BadUrl => ValueToken::BadUrl { span: token.span },
        CssTokenKind::Delim(value) => ValueToken::Delim {
            span: token.span,
            value: *value,
        },
        CssTokenKind::Number(number) => ValueToken::Number {
            span: token.span,
            kind: number.kind,
            text: build_value_text(input, &number.repr),
        },
        CssTokenKind::Percentage(number) => ValueToken::Percentage {
            span: token.span,
            kind: number.kind,
            text: build_value_text(input, &number.repr),
        },
        CssTokenKind::Dimension(dimension) => ValueToken::Dimension {
            span: token.span,
            kind: dimension.number.kind,
            number: build_value_text(input, &dimension.number.repr),
            unit: build_value_text(input, &dimension.unit),
        },
        CssTokenKind::UnicodeRange(range) => ValueToken::UnicodeRange {
            span: token.span,
            range: *range,
        },
        CssTokenKind::Colon => build_symbol_token(token.span, ValueSymbol::Colon),
        CssTokenKind::Semicolon => build_symbol_token(token.span, ValueSymbol::Semicolon),
        CssTokenKind::Comma => build_symbol_token(token.span, ValueSymbol::Comma),
        CssTokenKind::LeftSquareBracket => {
            build_symbol_token(token.span, ValueSymbol::LeftSquareBracket)
        }
        CssTokenKind::RightSquareBracket => {
            build_symbol_token(token.span, ValueSymbol::RightSquareBracket)
        }
        CssTokenKind::LeftParenthesis => {
            build_symbol_token(token.span, ValueSymbol::LeftParenthesis)
        }
        CssTokenKind::RightParenthesis => {
            build_symbol_token(token.span, ValueSymbol::RightParenthesis)
        }
        CssTokenKind::LeftCurlyBracket => {
            build_symbol_token(token.span, ValueSymbol::LeftCurlyBracket)
        }
        CssTokenKind::RightCurlyBracket => {
            build_symbol_token(token.span, ValueSymbol::RightCurlyBracket)
        }
        CssTokenKind::IncludeMatch => build_symbol_token(token.span, ValueSymbol::IncludeMatch),
        CssTokenKind::DashMatch => build_symbol_token(token.span, ValueSymbol::DashMatch),
        CssTokenKind::PrefixMatch => build_symbol_token(token.span, ValueSymbol::PrefixMatch),
        CssTokenKind::SuffixMatch => build_symbol_token(token.span, ValueSymbol::SuffixMatch),
        CssTokenKind::SubstringMatch => build_symbol_token(token.span, ValueSymbol::SubstringMatch),
        CssTokenKind::Column => build_symbol_token(token.span, ValueSymbol::Column),
        CssTokenKind::Cdo => build_symbol_token(token.span, ValueSymbol::Cdo),
        CssTokenKind::Cdc => build_symbol_token(token.span, ValueSymbol::Cdc),
        CssTokenKind::Eof => return None,
    })
}

fn build_symbol_token(span: crate::syntax::CssSpan, kind: ValueSymbol) -> ValueToken {
    ValueToken::Symbol { span, kind }
}

fn build_value_text(input: &CssInput, text: &CssTokenText) -> ValueText {
    ValueText {
        span: token_text_span(text),
        text: text.resolve(input).map(|text| text.into_owned()),
    }
}

pub(super) fn component_list_span(values: &[CssComponentValue]) -> Option<crate::syntax::CssSpan> {
    let first = values.first()?;
    let last = values.last()?;
    let first_span = component_value_span(first);
    let last_span = component_value_span(last);

    if first_span.input_id != last_span.input_id || last_span.end < first_span.start {
        return None;
    }

    crate::syntax::CssSpan::new(first_span.input_id, first_span.start, last_span.end)
}

fn component_value_span(value: &CssComponentValue) -> crate::syntax::CssSpan {
    match value {
        CssComponentValue::PreservedToken(token) => token.span,
        CssComponentValue::SimpleBlock(block) => block.span,
        CssComponentValue::Function(function) => function.span,
    }
}

pub(super) fn is_trivia(value: &CssComponentValue) -> bool {
    matches!(
        value,
        CssComponentValue::PreservedToken(token)
            if matches!(token.kind, CssTokenKind::Whitespace | CssTokenKind::Comment(_))
    )
}

fn last_non_trivia_index(values: &[CssComponentValue]) -> Option<usize> {
    values.iter().rposition(|value| !is_trivia(value))
}

fn matches_raw_important(name: &str) -> bool {
    name.eq_ignore_ascii_case("important")
}

fn is_bang_delim(value: &CssComponentValue) -> bool {
    matches!(
        value,
        CssComponentValue::PreservedToken(token)
            if matches!(token.kind, CssTokenKind::Delim('!'))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::{CssInput, CssToken, CssTokenKind, CssTokenText};

    #[test]
    fn build_value_components_ignores_eof_sentinel_tokens() {
        let input = CssInput::from("");
        let values = vec![CssComponentValue::PreservedToken(CssToken::new(
            CssTokenKind::Eof,
            input.span(0, 0).expect("eof span"),
        ))];

        assert!(build_value_components(&input, &values).is_empty());
    }

    #[test]
    fn split_important_annotation_ignores_non_monotonic_annotation_spans() {
        let input = CssInput::from("!important?!");
        let values = vec![
            CssComponentValue::PreservedToken(CssToken::new(
                CssTokenKind::Delim('!'),
                input.span(11, 12).expect("bang span"),
            )),
            CssComponentValue::PreservedToken(CssToken::new(
                CssTokenKind::Ident(CssTokenText::Span(
                    input.span(1, 10).expect("important payload span"),
                )),
                input.span(1, 10).expect("important token span"),
            )),
        ];

        let (preserved, annotation) =
            split_important_annotation(&input, &values, matches_raw_important);

        assert!(annotation.is_none());
        assert_eq!(preserved, values.as_slice());
    }
}
