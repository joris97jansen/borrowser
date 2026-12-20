use super::super::super::input::CssSpan;
use super::super::super::token::{CssTokenKind, CssTokenText};
use super::super::super::{DiagnosticKind, DiagnosticSeverity};
use super::super::model::{CssBlockKind, CssComponentValue, CssFunction, CssSimpleBlock};
use super::super::support::block_kind_for_opener;
use super::{ConsumedFunction, ConsumedSimpleBlock, ParseStep, ParserInvariant, StylesheetParser};

pub(super) fn component_span(value: &CssComponentValue) -> CssSpan {
    match value {
        CssComponentValue::PreservedToken(token) => token.span,
        CssComponentValue::SimpleBlock(block) => block.span,
        CssComponentValue::Function(function) => function.span,
    }
}

impl<'a> StylesheetParser<'a> {
    pub(in super::super) fn parse_media_prelude(&mut self) -> ParseStep<Vec<CssComponentValue>> {
        let eof = self.boundaries.eof_index();
        let parent = self.checked_span(0, self.input.len_bytes())?;
        let mut cursor = 0;
        let mut values = Vec::new();
        while cursor < eof {
            let token = self
                .tokens
                .get(cursor)
                .ok_or(ParserInvariant::InvalidLookup {
                    token_index: cursor,
                })?;
            if self.component_container_limit_reached(
                values.len(),
                token.span.start,
                "media prelude",
            ) {
                break;
            }
            let (value, next) = self.consume_component_value(cursor, eof, 0)?;
            self.checked_transition(cursor, next, eof)?;
            self.checked_child(component_span(&value), parent)?;
            values.push(value);
            cursor = next;
        }
        Ok(values)
    }

    pub(super) fn consume_component_value(
        &mut self,
        start: usize,
        parent_stop: usize,
        nesting_depth: usize,
    ) -> ParseStep<(CssComponentValue, usize)> {
        let expected_next = self.next_component_index(start, parent_stop)?;
        let (value, next) = match &self.tokens[start].kind {
            CssTokenKind::LeftCurlyBracket
            | CssTokenKind::LeftSquareBracket
            | CssTokenKind::LeftParenthesis => {
                let consumed = self.consume_simple_block(start, parent_stop, nesting_depth)?;
                (
                    CssComponentValue::SimpleBlock(consumed.block),
                    consumed.next_index,
                )
            }
            CssTokenKind::Function(_) => {
                let consumed = self.consume_function(start, parent_stop, nesting_depth)?;
                (
                    CssComponentValue::Function(consumed.function),
                    consumed.next_index,
                )
            }
            CssTokenKind::Eof => return Err(ParserInvariant::InvalidLookup { token_index: start }),
            _ => (
                CssComponentValue::PreservedToken(self.tokens[start].clone()),
                start + 1,
            ),
        };
        if next != expected_next {
            return Err(ParserInvariant::NoProgress {
                cursor: start,
                next,
            });
        }
        Ok((value, next))
    }

    pub(super) fn consume_simple_block(
        &mut self,
        start: usize,
        parent_stop: usize,
        nesting_depth: usize,
    ) -> ParseStep<ConsumedSimpleBlock> {
        let start_token = self
            .tokens
            .get(start)
            .ok_or(ParserInvariant::InvalidLookup { token_index: start })?
            .clone();
        let kind = block_kind_for_opener(&start_token.kind)
            .ok_or(ParserInvariant::InvalidLookup { token_index: start })?;
        let boundary = self.boundary(start, parent_stop)?;
        let eof = self.boundaries.eof_index();
        let span = self.checked_span(
            start_token.span.start,
            boundary.source_end(self.tokens, eof)?,
        )?;
        if nesting_depth >= self.options.limits.max_component_nesting_depth {
            self.stats.hit_limit = true;
            self.push_diagnostic(
                DiagnosticSeverity::Error,
                DiagnosticKind::LimitExceeded,
                start_token.span.start,
                format!(
                    "component nesting depth exceeded limit {}",
                    self.options.limits.max_component_nesting_depth
                ),
            );
            return self.recover_overdeep_simple_block(start, kind, parent_stop);
        }
        let mut cursor = start + 1;
        let mut value = Vec::new();
        while cursor < boundary.stop_index {
            let token = self
                .tokens
                .get(cursor)
                .ok_or(ParserInvariant::InvalidLookup {
                    token_index: cursor,
                })?;
            if self.component_container_limit_reached(value.len(), token.span.start, "simple block")
            {
                return self.recover_overfull_simple_block(start, kind, value, parent_stop);
            }
            let (child, next) =
                self.consume_component_value(cursor, boundary.stop_index, nesting_depth + 1)?;
            self.checked_transition(cursor, next, boundary.stop_index)?;
            self.checked_child(component_span(&child), span)?;
            value.push(child);
            cursor = next;
        }
        if cursor != boundary.stop_index {
            return Err(ParserInvariant::ParentEscape {
                start,
                next: cursor,
                parent_stop: boundary.stop_index,
            });
        }
        Ok(ConsumedSimpleBlock {
            block: CssSimpleBlock {
                span,
                kind,
                value,
                closed: boundary.is_closed(eof),
            },
            next_index: boundary.next_index(eof),
            closed: boundary.is_closed(eof),
        })
    }

    fn consume_function(
        &mut self,
        start: usize,
        parent_stop: usize,
        nesting_depth: usize,
    ) -> ParseStep<ConsumedFunction> {
        let start_token = self
            .tokens
            .get(start)
            .ok_or(ParserInvariant::InvalidLookup { token_index: start })?
            .clone();
        let name = match &start_token.kind {
            CssTokenKind::Function(name) => name.clone(),
            _ => return Err(ParserInvariant::InvalidLookup { token_index: start }),
        };
        let boundary = self.boundary(start, parent_stop)?;
        let eof = self.boundaries.eof_index();
        let span = self.checked_span(
            start_token.span.start,
            boundary.source_end(self.tokens, eof)?,
        )?;
        if nesting_depth >= self.options.limits.max_component_nesting_depth {
            self.stats.hit_limit = true;
            self.push_diagnostic(
                DiagnosticSeverity::Error,
                DiagnosticKind::LimitExceeded,
                start_token.span.start,
                format!(
                    "component nesting depth exceeded limit {}",
                    self.options.limits.max_component_nesting_depth
                ),
            );
            return self.recover_overdeep_function(start, name, parent_stop);
        }
        let mut cursor = start + 1;
        let mut value = Vec::new();
        while cursor < boundary.stop_index {
            let token = self
                .tokens
                .get(cursor)
                .ok_or(ParserInvariant::InvalidLookup {
                    token_index: cursor,
                })?;
            if self.component_container_limit_reached(value.len(), token.span.start, "function") {
                return self.recover_overfull_function(start, name, value, parent_stop);
            }
            let (child, next) =
                self.consume_component_value(cursor, boundary.stop_index, nesting_depth + 1)?;
            self.checked_transition(cursor, next, boundary.stop_index)?;
            self.checked_child(component_span(&child), span)?;
            value.push(child);
            cursor = next;
        }
        if cursor != boundary.stop_index {
            return Err(ParserInvariant::ParentEscape {
                start,
                next: cursor,
                parent_stop: boundary.stop_index,
            });
        }
        if !boundary.is_closed(eof) {
            self.push_diagnostic(
                DiagnosticSeverity::Warning,
                DiagnosticKind::UnexpectedEof,
                self.tokens[eof].span.start,
                "function recovered at EOF",
            );
        }
        Ok(ConsumedFunction {
            function: CssFunction {
                span,
                name,
                value,
                closed: boundary.is_closed(eof),
            },
            next_index: boundary.next_index(eof),
        })
    }

    fn recover_overfull_simple_block(
        &mut self,
        start: usize,
        kind: CssBlockKind,
        value: Vec<CssComponentValue>,
        parent_stop: usize,
    ) -> ParseStep<ConsumedSimpleBlock> {
        let boundary = self.boundary(start, parent_stop)?;
        let eof = self.boundaries.eof_index();
        let start_token = self
            .tokens
            .get(start)
            .ok_or(ParserInvariant::InvalidLookup { token_index: start })?;
        let span = self.checked_span(
            start_token.span.start,
            boundary.source_end(self.tokens, eof)?,
        )?;
        Ok(ConsumedSimpleBlock {
            block: CssSimpleBlock {
                span,
                kind,
                value,
                closed: boundary.is_closed(eof),
            },
            next_index: boundary.next_index(eof),
            closed: boundary.is_closed(eof),
        })
    }

    fn recover_overfull_function(
        &mut self,
        start: usize,
        name: CssTokenText,
        value: Vec<CssComponentValue>,
        parent_stop: usize,
    ) -> ParseStep<ConsumedFunction> {
        let boundary = self.boundary(start, parent_stop)?;
        let eof = self.boundaries.eof_index();
        let start_token = self
            .tokens
            .get(start)
            .ok_or(ParserInvariant::InvalidLookup { token_index: start })?;
        let span = self.checked_span(
            start_token.span.start,
            boundary.source_end(self.tokens, eof)?,
        )?;
        Ok(ConsumedFunction {
            function: CssFunction {
                span,
                name,
                value,
                closed: boundary.is_closed(eof),
            },
            next_index: boundary.next_index(eof),
        })
    }
}
