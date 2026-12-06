use super::super::super::input::CssSpan;
use super::super::super::token::CssTokenKind;
use super::super::super::{DiagnosticKind, DiagnosticSeverity};
use super::super::model::{CssDeclaration, CssDeclarationBlock};
use super::super::support::{skip_trivia_and_semicolons_until, skip_trivia_until};
use super::components::component_span;
use super::{
    ConsumedDeclarationBlock, DeclarationResult, ParseStep, ParserInvariant, StylesheetParser,
};

impl<'a> StylesheetParser<'a> {
    pub(in super::super) fn parse_declaration_list(
        &mut self,
        start: usize,
        parent_stop: usize,
        parent_span: CssSpan,
    ) -> ParseStep<Vec<CssDeclaration>> {
        let mut declarations = Vec::new();
        let mut cursor = start;
        loop {
            let Some(next) = skip_trivia_and_semicolons_until(self.tokens, cursor, parent_stop)
            else {
                return Err(ParserInvariant::InvalidLookup {
                    token_index: cursor,
                });
            };
            cursor = next;
            if cursor == parent_stop {
                break;
            }
            let token = self
                .tokens
                .get(cursor)
                .ok_or(ParserInvariant::InvalidLookup {
                    token_index: cursor,
                })?;
            if matches!(
                token.kind,
                CssTokenKind::Eof | CssTokenKind::RightCurlyBracket
            ) {
                break;
            }
            if declarations.len() >= self.options.limits.max_declarations_per_rule {
                self.stats.hit_limit = true;
                self.push_diagnostic(
                    DiagnosticSeverity::Error,
                    DiagnosticKind::LimitExceeded,
                    token.span.start,
                    format!(
                        "declaration count exceeded limit {}",
                        self.options.limits.max_declarations_per_rule
                    ),
                );
                break;
            }
            match self.consume_declaration(cursor, parent_stop)? {
                DeclarationResult::Parsed(declaration, next_index) => {
                    self.checked_transition(cursor, next_index, parent_stop)?;
                    self.checked_child(declaration.span, parent_span)?;
                    self.checked_child(declaration.value_span, declaration.span)?;
                    declarations.push(declaration);
                    cursor = next_index;
                }
                DeclarationResult::Skipped(next_index) => {
                    if next_index == cursor
                        && matches!(
                            self.tokens[cursor].kind,
                            CssTokenKind::RightCurlyBracket | CssTokenKind::Eof
                        )
                    {
                        break;
                    }
                    self.checked_transition(cursor, next_index, parent_stop)?;
                    cursor = next_index;
                }
                DeclarationResult::End => break,
            }
        }
        Ok(declarations)
    }

    fn consume_declaration(
        &mut self,
        start: usize,
        parent_stop: usize,
    ) -> ParseStep<DeclarationResult> {
        let token = self
            .tokens
            .get(start)
            .ok_or(ParserInvariant::InvalidLookup { token_index: start })?;
        let name = match &token.kind {
            CssTokenKind::Ident(name) => name.clone(),
            _ => {
                self.push_diagnostic(
                    DiagnosticSeverity::Warning,
                    DiagnosticKind::InvalidDeclaration,
                    token.span.start,
                    "ignored declaration with invalid property name",
                );
                return Ok(DeclarationResult::Skipped(
                    self.recover_after_invalid_declaration(start, parent_stop)?,
                ));
            }
        };
        let property_offset = token.span.start;
        let mut cursor = skip_trivia_until(self.tokens, start + 1, parent_stop).ok_or(
            ParserInvariant::InvalidLookup {
                token_index: start + 1,
            },
        )?;
        if cursor == parent_stop {
            self.push_diagnostic(
                DiagnosticSeverity::Warning,
                DiagnosticKind::InvalidDeclaration,
                property_offset,
                "ignored declaration without `:` delimiter",
            );
            return Ok(DeclarationResult::End);
        }
        let colon_token = self
            .tokens
            .get(cursor)
            .ok_or(ParserInvariant::InvalidLookup {
                token_index: cursor,
            })?;
        if !matches!(colon_token.kind, CssTokenKind::Colon) {
            self.push_diagnostic(
                DiagnosticSeverity::Warning,
                DiagnosticKind::InvalidDeclaration,
                property_offset,
                "ignored declaration without `:` delimiter",
            );
            return Ok(DeclarationResult::Skipped(
                self.recover_after_invalid_declaration(cursor, parent_stop)?,
            ));
        }
        let value_start = colon_token.span.end;
        cursor += 1;
        let value_end_index = self.find_declaration_boundary(cursor, parent_stop)?;
        let end_token = self
            .tokens
            .get(value_end_index)
            .ok_or(ParserInvariant::InvalidLookup {
                token_index: value_end_index,
            })?;
        let value_span = self.checked_span(value_start, end_token.span.start)?;

        let mut value = Vec::new();
        let mut value_cursor = cursor;
        while value_cursor < value_end_index {
            let value_token =
                self.tokens
                    .get(value_cursor)
                    .ok_or(ParserInvariant::InvalidLookup {
                        token_index: value_cursor,
                    })?;
            if self.component_container_limit_reached(
                value.len(),
                value_token.span.start,
                "declaration value",
            ) {
                break;
            }
            let (component_value, next) =
                self.consume_component_value(value_cursor, value_end_index, 0)?;
            self.checked_transition(value_cursor, next, value_end_index)?;
            self.checked_child(component_span(&component_value), value_span)?;
            value.push(component_value);
            value_cursor = next;
        }
        let span = self.checked_span(token.span.start, end_token.span.end)?;
        self.checked_child(value_span, span)?;
        let next_index = if matches!(end_token.kind, CssTokenKind::Semicolon) {
            value_end_index + 1
        } else {
            value_end_index
        };
        Ok(DeclarationResult::Parsed(
            CssDeclaration {
                span,
                name,
                value,
                value_span,
            },
            next_index,
        ))
    }

    pub(super) fn consume_declaration_block(
        &mut self,
        start: usize,
        parent_stop: usize,
    ) -> ParseStep<ConsumedDeclarationBlock> {
        let start_token = self
            .tokens
            .get(start)
            .ok_or(ParserInvariant::InvalidLookup { token_index: start })?
            .clone();
        if !matches!(start_token.kind, CssTokenKind::LeftCurlyBracket) {
            return Err(ParserInvariant::InvalidLookup { token_index: start });
        }
        let boundary = self.boundary(start, parent_stop)?;
        let eof = self.boundaries.eof_index();
        let span = self.checked_span(
            start_token.span.start,
            boundary.source_end(self.tokens, eof)?,
        )?;
        let declarations = self.parse_declaration_list(start + 1, boundary.stop_index, span)?;
        self.stats.declarations_emitted += declarations.len();
        Ok(ConsumedDeclarationBlock {
            block: CssDeclarationBlock { span, declarations },
            next_index: boundary.next_index(eof),
            closed: boundary.is_closed(eof),
        })
    }

    fn find_declaration_boundary(&self, start: usize, parent_stop: usize) -> ParseStep<usize> {
        let mut cursor = start;
        while cursor < parent_stop {
            let token = self
                .tokens
                .get(cursor)
                .ok_or(ParserInvariant::InvalidLookup {
                    token_index: cursor,
                })?;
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
}
