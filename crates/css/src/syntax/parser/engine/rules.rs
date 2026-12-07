use super::super::super::token::{CssTokenKind, CssTokenText};
use super::super::super::{DiagnosticKind, DiagnosticSeverity};
use super::super::model::{
    CssAtRule, CssComponentValue, CssQualifiedRule, CssRule, CssSimpleBlock, CssStylesheet,
};
use super::super::support::{prelude_start_offset, skip_trivia};
use super::components::component_span;
use super::{ParseStep, ParserInvariant, RuleParseResult, StylesheetParser};

impl<'a> StylesheetParser<'a> {
    pub(in super::super) fn parse_stylesheet(&mut self) -> ParseStep<CssStylesheet> {
        let mut rules = Vec::new();
        let mut cursor = 0usize;
        let eof = self.boundaries.eof_index();
        let input_span = self.checked_span(0, self.input.len_bytes())?;
        while let Some(next) = skip_trivia(self.tokens, cursor) {
            cursor = next;
            if cursor == eof {
                break;
            }
            let token = self
                .tokens
                .get(cursor)
                .ok_or(ParserInvariant::InvalidLookup {
                    token_index: cursor,
                })?;
            match token.kind {
                CssTokenKind::Semicolon => {
                    self.push_diagnostic(
                        DiagnosticSeverity::Warning,
                        DiagnosticKind::UnexpectedToken,
                        token.span.start,
                        "ignored unexpected top-level `;` token",
                    );
                    cursor += 1;
                    continue;
                }
                CssTokenKind::RightCurlyBracket => {
                    self.push_diagnostic(
                        DiagnosticSeverity::Warning,
                        DiagnosticKind::UnexpectedToken,
                        token.span.start,
                        "ignored unexpected top-level `}` token",
                    );
                    cursor += 1;
                    continue;
                }
                CssTokenKind::Eof => {
                    return Err(ParserInvariant::InvalidLookup {
                        token_index: cursor,
                    });
                }
                _ => {}
            }
            if rules.len() >= self.options.limits.max_rules {
                self.stats.hit_limit = true;
                self.push_diagnostic(
                    DiagnosticSeverity::Error,
                    DiagnosticKind::LimitExceeded,
                    token.span.start,
                    format!(
                        "rule count exceeded limit {}",
                        self.options.limits.max_rules
                    ),
                );
                break;
            }
            match self.consume_rule(cursor)? {
                RuleParseResult::Parsed(rule, next_cursor) => {
                    self.checked_transition(cursor, next_cursor, eof)?;
                    let span = match &rule {
                        CssRule::Qualified(rule) => rule.span,
                        CssRule::At(rule) => rule.span,
                    };
                    self.checked_child(span, input_span)?;
                    if let CssRule::Qualified(qualified) = &rule {
                        self.stats.declarations_emitted += qualified.block.declarations.len();
                    }
                    rules.push(rule);
                    cursor = next_cursor;
                }
                RuleParseResult::Skipped(next_cursor) => {
                    self.checked_transition(cursor, next_cursor, eof)?;
                    cursor = next_cursor;
                }
                RuleParseResult::End => break,
            }
        }
        Ok(CssStylesheet { rules })
    }

    fn consume_rule(&mut self, start: usize) -> ParseStep<RuleParseResult> {
        let token = self
            .tokens
            .get(start)
            .ok_or(ParserInvariant::InvalidLookup { token_index: start })?;
        match token.kind {
            CssTokenKind::AtKeyword(_) => {
                let (rule, next) = self.consume_at_rule(start)?;
                Ok(RuleParseResult::Parsed(CssRule::At(rule), next))
            }
            _ => self.consume_qualified_rule(start),
        }
    }

    fn complete_at_rule(
        &self,
        start: usize,
        name: CssTokenText,
        prelude: Vec<CssComponentValue>,
        block: Option<CssSimpleBlock>,
        end_byte: usize,
        next_index: usize,
    ) -> ParseStep<(CssAtRule, usize)> {
        let start_token = self
            .tokens
            .get(start)
            .ok_or(ParserInvariant::InvalidLookup { token_index: start })?;
        let span = self.checked_span(start_token.span.start, end_byte)?;
        for value in &prelude {
            self.checked_child(component_span(value), span)?;
        }
        if let Some(block) = &block {
            self.checked_child(block.span, span)?;
        }
        self.checked_transition(start, next_index, self.boundaries.eof_index())?;
        Ok((
            CssAtRule {
                span,
                name,
                prelude,
                block,
            },
            next_index,
        ))
    }

    fn consume_at_rule(&mut self, start: usize) -> ParseStep<(CssAtRule, usize)> {
        let start_token = self
            .tokens
            .get(start)
            .ok_or(ParserInvariant::InvalidLookup { token_index: start })?
            .clone();
        let name = match &start_token.kind {
            CssTokenKind::AtKeyword(name) => name.clone(),
            _ => return Err(ParserInvariant::InvalidLookup { token_index: start }),
        };
        let eof = self.boundaries.eof_index();
        let mut cursor = start + 1;
        let mut prelude = Vec::new();
        loop {
            let token = self
                .tokens
                .get(cursor)
                .ok_or(ParserInvariant::InvalidLookup {
                    token_index: cursor,
                })?
                .clone();
            match token.kind {
                CssTokenKind::Semicolon => {
                    return self.complete_at_rule(
                        start,
                        name,
                        prelude,
                        None,
                        token.span.end,
                        cursor + 1,
                    );
                }
                CssTokenKind::LeftCurlyBracket => {
                    let consumed = self.consume_simple_block(cursor, eof, 0)?;
                    if !consumed.closed {
                        self.push_diagnostic(
                            DiagnosticSeverity::Warning, DiagnosticKind::UnexpectedEof,
                            consumed.block.span.end,
                            "reached EOF before closing at-rule block; trailing block recovered at EOF",
                        );
                    }
                    let end = consumed.block.span.end;
                    return self.complete_at_rule(
                        start,
                        name,
                        prelude,
                        Some(consumed.block),
                        end,
                        consumed.next_index,
                    );
                }
                CssTokenKind::Eof => {
                    self.push_diagnostic(
                        DiagnosticSeverity::Warning,
                        DiagnosticKind::UnexpectedEof,
                        token.span.start,
                        "reached EOF before terminating at-rule; recovered at EOF",
                    );
                    return self.complete_at_rule(
                        start,
                        name,
                        prelude,
                        None,
                        token.span.start,
                        cursor,
                    );
                }
                CssTokenKind::RightCurlyBracket => {
                    self.push_diagnostic(
                        DiagnosticSeverity::Warning,
                        DiagnosticKind::UnexpectedToken,
                        token.span.start,
                        "terminated malformed at-rule at `}` recovery point",
                    );
                    return self.complete_at_rule(
                        start,
                        name,
                        prelude,
                        None,
                        token.span.start,
                        cursor + 1,
                    );
                }
                _ => {
                    if self.selector_prelude_limit_reached(prelude.len(), token.span.start) {
                        let next = self.recover_after_rule_prelude_limit(cursor)?;
                        return self.complete_at_rule(
                            start,
                            name,
                            prelude,
                            None,
                            token.span.start,
                            next,
                        );
                    }
                    let (value, next) = self.consume_component_value(cursor, eof, 0)?;
                    self.checked_transition(cursor, next, eof)?;
                    prelude.push(value);
                    cursor = next;
                }
            }
        }
    }

    fn consume_qualified_rule(&mut self, start: usize) -> ParseStep<RuleParseResult> {
        let eof = self.boundaries.eof_index();
        let mut cursor = start;
        let mut prelude = Vec::new();
        loop {
            let token = self
                .tokens
                .get(cursor)
                .ok_or(ParserInvariant::InvalidLookup {
                    token_index: cursor,
                })?
                .clone();
            match token.kind {
                CssTokenKind::LeftCurlyBracket => {
                    let consumed = self.consume_declaration_block(cursor, eof)?;
                    if prelude.is_empty() {
                        self.push_diagnostic(
                            DiagnosticSeverity::Warning,
                            DiagnosticKind::UnexpectedToken,
                            token.span.start,
                            "ignored qualified rule with empty prelude and recovered at block end",
                        );
                        return Ok(RuleParseResult::Skipped(consumed.next_index));
                    }
                    let start_offset = prelude_start_offset(&prelude).unwrap_or(token.span.start);
                    let span = self.checked_span(start_offset, consumed.block.span.end)?;
                    for value in &prelude {
                        self.checked_child(component_span(value), span)?;
                    }
                    self.checked_child(consumed.block.span, span)?;
                    if !consumed.closed {
                        self.push_diagnostic(
                            DiagnosticSeverity::Warning,
                            DiagnosticKind::UnexpectedEof,
                            consumed.block.span.end,
                            "reached EOF before closing `}`; trailing block recovered at EOF",
                        );
                    }
                    return Ok(RuleParseResult::Parsed(
                        CssRule::Qualified(CssQualifiedRule {
                            span,
                            prelude,
                            block: consumed.block,
                        }),
                        consumed.next_index,
                    ));
                }
                CssTokenKind::Semicolon => {
                    self.push_diagnostic(
                        DiagnosticSeverity::Warning,
                        DiagnosticKind::UnexpectedToken,
                        token.span.start,
                        "terminated malformed qualified rule at `;` recovery point",
                    );
                    return Ok(RuleParseResult::Skipped(cursor + 1));
                }
                CssTokenKind::RightCurlyBracket => {
                    self.push_diagnostic(
                        DiagnosticSeverity::Warning,
                        DiagnosticKind::UnexpectedToken,
                        token.span.start,
                        "terminated malformed qualified rule at `}` recovery point",
                    );
                    return Ok(RuleParseResult::Skipped(cursor + 1));
                }
                CssTokenKind::Eof => {
                    self.push_diagnostic(
                        DiagnosticSeverity::Warning,
                        DiagnosticKind::UnexpectedEof,
                        token.span.start,
                        "reached EOF before opening declaration block for qualified rule",
                    );
                    return Ok(RuleParseResult::End);
                }
                _ => {
                    if self.selector_prelude_limit_reached(prelude.len(), token.span.start) {
                        return Ok(RuleParseResult::Skipped(
                            self.recover_after_rule_prelude_limit(cursor)?,
                        ));
                    }
                    let (value, next) = self.consume_component_value(cursor, eof, 0)?;
                    self.checked_transition(cursor, next, eof)?;
                    prelude.push(value);
                    cursor = next;
                }
            }
        }
    }

    fn recover_after_rule_prelude_limit(&self, start: usize) -> ParseStep<usize> {
        let eof = self.boundaries.eof_index();
        let mut cursor = start;
        while cursor < eof {
            let token = self
                .tokens
                .get(cursor)
                .ok_or(ParserInvariant::InvalidLookup {
                    token_index: cursor,
                })?;
            match token.kind {
                CssTokenKind::Semicolon | CssTokenKind::RightCurlyBracket => return Ok(cursor + 1),
                CssTokenKind::LeftCurlyBracket => {
                    return Ok(self.boundary(cursor, eof)?.next_index(eof));
                }
                _ => cursor = self.next_component_index(cursor, eof)?,
            }
        }
        Ok(eof)
    }
}
