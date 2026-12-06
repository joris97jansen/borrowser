use super::super::super::input::{CssInput, CssSpan};
use super::super::super::token::{CssToken, CssTokenKind};
use super::super::super::{
    DiagnosticKind, DiagnosticSeverity, ParseOptions, ParseStats, SyntaxDiagnostic, push_diagnostic,
};
use super::{ParseStep, ParserInvariant};

const NON_OPENER: usize = usize::MAX;

pub(super) struct ComponentBoundaries {
    stop_by_opener: Vec<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct ComponentBoundary {
    pub(super) stop_index: usize,
}

fn is_opener(kind: &CssTokenKind) -> bool {
    matches!(
        kind,
        CssTokenKind::Function(_)
            | CssTokenKind::LeftCurlyBracket
            | CssTokenKind::LeftSquareBracket
            | CssTokenKind::LeftParenthesis
    )
}

fn closes(opener: &CssTokenKind, closer: &CssTokenKind) -> bool {
    matches!(
        (opener, closer),
        (
            CssTokenKind::Function(_) | CssTokenKind::LeftParenthesis,
            CssTokenKind::RightParenthesis
        ) | (
            CssTokenKind::LeftSquareBracket,
            CssTokenKind::RightSquareBracket
        ) | (
            CssTokenKind::LeftCurlyBracket,
            CssTokenKind::RightCurlyBracket
        )
    )
}

impl ComponentBoundaries {
    pub(super) fn build(tokens: &[CssToken]) -> ParseStep<Self> {
        let eof_index = tokens
            .len()
            .checked_sub(1)
            .filter(|&index| matches!(tokens[index].kind, CssTokenKind::Eof))
            .ok_or(ParserInvariant::InvalidLookup {
                token_index: tokens.len(),
            })?;
        let openers = tokens[..eof_index]
            .iter()
            .filter(|token| is_opener(&token.kind))
            .count();
        let mut stop_by_opener = Vec::with_capacity(tokens.len());
        stop_by_opener.resize(tokens.len(), NON_OPENER);
        let mut stack = Vec::with_capacity(openers);
        for (index, token) in tokens[..eof_index].iter().enumerate() {
            if is_opener(&token.kind) {
                stop_by_opener[index] = eof_index;
                stack.push(index);
            } else if let Some(&top) = stack.last() {
                if closes(&tokens[top].kind, &token.kind) {
                    stop_by_opener[top] = index;
                    stack.pop();
                }
            }
        }
        drop(stack);
        Ok(Self { stop_by_opener })
    }

    pub(super) fn eof_index(&self) -> usize {
        self.stop_by_opener.len() - 1
    }

    pub(super) fn boundary(
        &self,
        tokens: &[CssToken],
        opener: usize,
        parent_stop: usize,
    ) -> ParseStep<ComponentBoundary> {
        let eof = self.eof_index();
        if tokens.len() != self.stop_by_opener.len()
            || parent_stop > eof
            || opener >= parent_stop
            || !tokens
                .get(opener)
                .is_some_and(|token| is_opener(&token.kind))
        {
            return Err(ParserInvariant::InvalidLookup {
                token_index: opener,
            });
        }
        let stop = self.stop_by_opener[opener];
        if stop == NON_OPENER || stop <= opener || stop > eof {
            return Err(ParserInvariant::InvalidLookup {
                token_index: opener,
            });
        }
        if stop != eof && !closes(&tokens[opener].kind, &tokens[stop].kind) {
            return Err(ParserInvariant::InvalidLookup {
                token_index: opener,
            });
        }
        let next = if stop == eof { eof } else { stop + 1 };
        if next > parent_stop {
            return Err(ParserInvariant::ParentEscape {
                start: opener,
                next,
                parent_stop,
            });
        }
        Ok(ComponentBoundary { stop_index: stop })
    }

    pub(super) fn next_component_index(
        &self,
        tokens: &[CssToken],
        cursor: usize,
        parent_stop: usize,
    ) -> ParseStep<usize> {
        let eof = self.eof_index();
        if tokens.len() != self.stop_by_opener.len() || cursor >= parent_stop || parent_stop > eof {
            return Err(ParserInvariant::InvalidLookup {
                token_index: cursor,
            });
        }
        let token = &tokens[cursor];
        if matches!(token.kind, CssTokenKind::Eof) {
            return Err(ParserInvariant::InvalidLookup {
                token_index: cursor,
            });
        }
        let next = if is_opener(&token.kind) {
            self.boundary(tokens, cursor, parent_stop)?.next_index(eof)
        } else {
            cursor + 1
        };
        if next <= cursor {
            return Err(ParserInvariant::NoProgress { cursor, next });
        }
        if next > parent_stop {
            return Err(ParserInvariant::ParentEscape {
                start: cursor,
                next,
                parent_stop,
            });
        }
        Ok(next)
    }
}

#[cfg(test)]
mod component_boundary_index_tests {
    use super::super::super::super::tokenize_str_with_options;
    use super::*;

    fn indexed(source: &str) -> (Vec<CssToken>, ComponentBoundaries) {
        let lexed = tokenize_str_with_options(source, &ParseOptions::stylesheet());
        let boundaries = ComponentBoundaries::build(&lexed.tokens).unwrap();
        (lexed.tokens, boundaries)
    }

    #[test]
    fn component_boundary_index_tests_matched_mixed_nesting() {
        let (tokens, index) = indexed("f([{}])");
        let eof = index.eof_index();
        let openers = (0..eof)
            .filter(|&i| is_opener(&tokens[i].kind))
            .collect::<Vec<_>>();
        assert_eq!(openers.len(), 3);
        for opener in openers {
            let boundary = index.boundary(&tokens, opener, eof).unwrap();
            assert!(boundary.is_closed(eof));
            assert!(boundary.next_index(eof) <= eof);
            assert_eq!(
                index.next_component_index(&tokens, opener, eof).unwrap(),
                boundary.next_index(eof)
            );
        }
        assert_eq!(index.next_component_index(&tokens, 0, eof).unwrap(), eof);
    }

    #[test]
    fn component_boundary_index_tests_unclosed_shared_eof_and_invalid_lookup() {
        let (tokens, index) = indexed("f([x");
        let eof = index.eof_index();
        for opener in 0..eof {
            if is_opener(&tokens[opener].kind) {
                let boundary = index.boundary(&tokens, opener, eof).unwrap();
                assert_eq!(boundary.stop_index, eof);
                assert_eq!(boundary.next_index(eof), eof);
                assert_eq!(
                    boundary.source_end(&tokens, eof).unwrap(),
                    tokens[eof].span.start
                );
            }
        }
        assert!(matches!(
            index.next_component_index(&tokens, eof, eof),
            Err(ParserInvariant::InvalidLookup { token_index }) if token_index == eof
        ));
        assert!(matches!(
            index.boundary(&tokens, 0, 0),
            Err(ParserInvariant::InvalidLookup { token_index: 0 })
        ));
    }

    #[test]
    fn component_boundary_index_tests_mismatched_closer_does_not_close_top() {
        let (tokens, index) = indexed("f([})");
        let eof = index.eof_index();
        let function = index.boundary(&tokens, 0, eof).unwrap();
        assert_eq!(function.stop_index, eof);
        let square = (0..eof)
            .find(|&i| matches!(tokens[i].kind, CssTokenKind::LeftSquareBracket))
            .unwrap();
        assert_eq!(
            index.boundary(&tokens, square, eof).unwrap().stop_index,
            eof
        );
    }

    #[test]
    fn component_boundary_index_tests_eof_only_and_empty_token_budget() {
        let (tokens, index) = indexed("");
        assert_eq!(index.eof_index(), 0);
        assert!(index.next_component_index(&tokens, 0, 0).is_err());
        let mut options = ParseOptions::stylesheet();
        options.limits.max_lexical_tokens = 0;
        let limited = tokenize_str_with_options("f([x])", &options);
        let boundaries = ComponentBoundaries::build(&limited.tokens).unwrap();
        assert_eq!(boundaries.eof_index(), 0);
        assert!(matches!(
            boundaries.next_component_index(&limited.tokens, 0, 0),
            Err(ParserInvariant::InvalidLookup { token_index: 0 })
        ));
    }

    #[test]
    fn component_boundary_index_tests_typed_transition_and_span_failures() {
        let (tokens, index) = indexed("f(é)");
        let eof = index.eof_index();
        assert!(matches!(
            index.boundary(&tokens, 0, 2),
            Err(ParserInvariant::ParentEscape {
                start: 0,
                next: 3,
                parent_stop: 2
            })
        ));
        let options = ParseOptions::stylesheet();
        let tokenization = tokenize_str_with_options("f(é)", &options);
        let mut diagnostics = Vec::new();
        let mut stats = ParseStats::default();
        let parser = StylesheetParser::new(
            &tokenization.input,
            &tokenization.tokens,
            &options,
            0,
            &mut diagnostics,
            &mut stats,
        )
        .unwrap();
        assert!(matches!(
            parser.checked_transition(1, 1, eof),
            Err(ParserInvariant::NoProgress { cursor: 1, next: 1 })
        ));
        assert!(matches!(
            parser.checked_transition(0, eof + 1, eof),
            Err(ParserInvariant::ParentEscape { start: 0, next, parent_stop })
                if next == eof + 1 && parent_stop == eof
        ));
        let parent = parser.input.span(0, parser.input.len_bytes()).unwrap();
        let foreign = CssInput::from_string("f(é)".to_string());
        let foreign_child = foreign.span(0, 1).unwrap();
        assert!(matches!(
            parser.checked_child(foreign_child, parent),
            Err(ParserInvariant::ChildSpanEscape { child, .. }) if child == foreign_child
        ));
        let escaping = CssSpan::new(parser.input.id(), 0, parser.input.len_bytes() + 1).unwrap();
        assert!(matches!(
            parser.checked_child(escaping, parent),
            Err(ParserInvariant::ChildSpanEscape { child, .. }) if child == escaping
        ));
        let mid_utf8 = CssSpan::new(parser.input.id(), 3, 4).unwrap();
        assert!(matches!(
            parser.checked_child(mid_utf8, parent),
            Err(ParserInvariant::ChildSpanEscape { child, .. }) if child == mid_utf8
        ));
        assert!(matches!(
            parser.checked_span(3, 4),
            Err(ParserInvariant::InvalidSpan { start: 3, end: 4 })
        ));
    }
}

impl ComponentBoundary {
    pub(super) fn is_closed(self, eof_index: usize) -> bool {
        self.stop_index != eof_index
    }

    pub(super) fn next_index(self, eof_index: usize) -> usize {
        if self.is_closed(eof_index) {
            self.stop_index + 1
        } else {
            eof_index
        }
    }

    pub(super) fn source_end(self, tokens: &[CssToken], eof_index: usize) -> ParseStep<usize> {
        let token = tokens
            .get(self.stop_index)
            .ok_or(ParserInvariant::InvalidLookup {
                token_index: self.stop_index,
            })?;
        Ok(if self.is_closed(eof_index) {
            token.span.end
        } else {
            token.span.start
        })
    }
}

pub(in super::super) struct StylesheetParser<'a> {
    pub(super) input: &'a CssInput,
    pub(super) tokens: &'a [CssToken],
    pub(super) options: &'a ParseOptions,
    pub(super) base_offset: usize,
    pub(super) diagnostics: &'a mut Vec<SyntaxDiagnostic>,
    pub(super) stats: &'a mut ParseStats,
    pub(super) boundaries: ComponentBoundaries,
}

impl<'a> StylesheetParser<'a> {
    pub(in super::super) fn new(
        input: &'a CssInput,
        tokens: &'a [CssToken],
        options: &'a ParseOptions,
        base_offset: usize,
        diagnostics: &'a mut Vec<SyntaxDiagnostic>,
        stats: &'a mut ParseStats,
    ) -> ParseStep<Self> {
        let boundaries = ComponentBoundaries::build(tokens)?;
        Ok(Self {
            input,
            tokens,
            options,
            base_offset,
            diagnostics,
            stats,
            boundaries,
        })
    }

    #[cfg(test)]
    pub(in super::super) fn invalidate_first_function_boundary_for_test(&mut self) {
        let opener = self
            .tokens
            .iter()
            .position(|token| matches!(token.kind, CssTokenKind::Function(_)))
            .expect("test fixture must contain a function token");
        self.boundaries.stop_by_opener[opener] = NON_OPENER;
    }

    pub(super) fn boundary(
        &self,
        start: usize,
        parent_stop: usize,
    ) -> ParseStep<ComponentBoundary> {
        self.boundaries.boundary(self.tokens, start, parent_stop)
    }

    pub(super) fn next_component_index(
        &self,
        start: usize,
        parent_stop: usize,
    ) -> ParseStep<usize> {
        self.boundaries
            .next_component_index(self.tokens, start, parent_stop)
    }

    pub(super) fn checked_transition(
        &self,
        cursor: usize,
        next: usize,
        parent_stop: usize,
    ) -> ParseStep<()> {
        if next <= cursor {
            Err(ParserInvariant::NoProgress { cursor, next })
        } else if next > parent_stop {
            Err(ParserInvariant::ParentEscape {
                start: cursor,
                next,
                parent_stop,
            })
        } else {
            Ok(())
        }
    }

    pub(super) fn checked_child(&self, child: CssSpan, parent: CssSpan) -> ParseStep<()> {
        if child.input_id != self.input.id()
            || parent.input_id != self.input.id()
            || child.start < parent.start
            || child.end > parent.end
            || child.start > child.end
            || !self.input.as_str().is_char_boundary(child.start)
            || !self.input.as_str().is_char_boundary(child.end)
        {
            return Err(ParserInvariant::ChildSpanEscape { child, parent });
        }
        Ok(())
    }

    pub(super) fn push_diagnostic(
        &mut self,
        severity: DiagnosticSeverity,
        kind: DiagnosticKind,
        byte_offset: usize,
        message: impl Into<String>,
    ) {
        push_diagnostic(
            self.options,
            self.diagnostics,
            self.stats,
            severity,
            kind,
            self.base_offset.saturating_add(byte_offset),
            message,
        );
    }

    pub(super) fn component_container_limit_reached(
        &mut self,
        len: usize,
        byte_offset: usize,
        label: &str,
    ) -> bool {
        if len < self.options.limits.max_component_values_per_container {
            return false;
        }

        self.stats.hit_limit = true;
        self.push_diagnostic(
            DiagnosticSeverity::Error,
            DiagnosticKind::LimitExceeded,
            byte_offset,
            format!(
                "{label} component value count exceeded limit {}",
                self.options.limits.max_component_values_per_container
            ),
        );
        true
    }

    pub(super) fn selector_prelude_limit_reached(
        &mut self,
        len: usize,
        byte_offset: usize,
    ) -> bool {
        if len < self.options.limits.max_selector_component_values {
            return false;
        }

        self.stats.hit_limit = true;
        self.push_diagnostic(
            DiagnosticSeverity::Error,
            DiagnosticKind::LimitExceeded,
            byte_offset,
            format!(
                "selector prelude component value count exceeded limit {}",
                self.options.limits.max_selector_component_values
            ),
        );
        true
    }

    pub(super) fn checked_span(&self, start: usize, end: usize) -> ParseStep<CssSpan> {
        self.input
            .span(start, end)
            .ok_or(ParserInvariant::InvalidSpan { start, end })
    }
}
