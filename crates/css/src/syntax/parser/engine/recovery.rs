use super::super::super::token::{CssTokenKind, CssTokenText};
use super::super::model::{CssBlockKind, CssFunction, CssSimpleBlock};
use super::super::support::is_declaration_start;
use super::{ConsumedFunction, ConsumedSimpleBlock, ParseStep, ParserInvariant, StylesheetParser};

impl<'a> StylesheetParser<'a> {
    pub(super) fn recover_after_invalid_declaration(
        &self,
        start: usize,
        parent_stop: usize,
    ) -> ParseStep<usize> {
        let boundary = self.find_declaration_recovery_boundary(start, parent_stop)?;
        Ok(
            if boundary < parent_stop
                && matches!(self.tokens[boundary].kind, CssTokenKind::Semicolon)
            {
                boundary + 1
            } else {
                boundary
            },
        )
    }

    fn find_declaration_recovery_boundary(
        &self,
        start: usize,
        parent_stop: usize,
    ) -> ParseStep<usize> {
        let mut cursor = start;
        while cursor < parent_stop {
            let token = self
                .tokens
                .get(cursor)
                .ok_or(ParserInvariant::InvalidLookup {
                    token_index: cursor,
                })?;
            if cursor > start && is_declaration_start(self.tokens, cursor, parent_stop) {
                return Ok(cursor);
            }
            if matches!(
                token.kind,
                CssTokenKind::Semicolon | CssTokenKind::RightCurlyBracket
            ) {
                return Ok(cursor);
            }
            cursor = self.next_component_index(cursor, parent_stop)?;
        }
        Ok(parent_stop)
    }

    pub(super) fn recover_overdeep_simple_block(
        &mut self,
        start: usize,
        kind: CssBlockKind,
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
                value: Vec::new(),
                closed: boundary.is_closed(eof),
            },
            next_index: boundary.next_index(eof),
            closed: boundary.is_closed(eof),
        })
    }

    pub(super) fn recover_overdeep_function(
        &mut self,
        start: usize,
        name: CssTokenText,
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
                value: Vec::new(),
                closed: boundary.is_closed(eof),
            },
            next_index: boundary.next_index(eof),
        })
    }
}
