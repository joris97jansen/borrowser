use super::super::super::token::{CssTokenKind, CssTokenText};
use super::super::super::{DiagnosticKind, DiagnosticSeverity};
use super::super::model::{
    CssAtRule, CssComponentValue, CssQualifiedRule, CssRule, CssSimpleBlock, CssStylesheet,
};
use super::super::support::{prelude_start_offset, skip_trivia, skip_trivia_until};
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
            _ => self.consume_qualified_rule(start, self.boundaries.eof_index()),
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
                        let next = self.recover_after_rule_prelude_limit(cursor, eof)?;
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

    fn consume_qualified_rule(&mut self, start: usize, eof: usize) -> ParseStep<RuleParseResult> {
        let mut cursor = start;
        let mut prelude = Vec::new();
        loop {
            if cursor == eof && eof != self.boundaries.eof_index() {
                return Ok(RuleParseResult::End);
            }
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
                            self.recover_after_rule_prelude_limit(cursor, eof)?,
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

    fn recover_after_rule_prelude_limit(&self, start: usize, eof: usize) -> ParseStep<usize> {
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

struct GroupCursor {
    cursor: usize,
    stop: usize,
    span: crate::syntax::CssSpan,
    parent: Option<usize>,
}

impl StylesheetParser<'_> {
    pub(in super::super) fn limited(&self) -> bool {
        self.stats.hit_limit || self.stats.had_invariant_violation
    }

    /// The preserved outer component tree already checked depth and per-container
    /// limits. Descend only into recognized groups, skipping other blocks in O(1).
    pub(in super::super) fn parse_groups(
        &mut self,
        sheet: &CssStylesheet,
        group: super::GroupPredicate,
        children: &mut Vec<super::super::NestedSyntax>,
    ) -> ParseStep<()> {
        let mut stack = Vec::new();
        for (root, rule) in sheet.rules.iter().enumerate() {
            let CssRule::At(at) = rule else { continue };
            let Some(block) = &at.block else { continue };
            if !group(self.input, &at.name) {
                continue;
            }
            let opener = self
                .tokens
                .partition_point(|token| token.span.start < block.span.start);
            let stop = self
                .boundary(opener, self.boundaries.eof_index())?
                .stop_index;
            stack.push(GroupCursor {
                cursor: opener + 1,
                stop,
                span: block.span,
                parent: None,
            });
            while let Some(frame) = stack.last_mut() {
                let stop = frame.stop;
                let start = skip_trivia_until(self.tokens, frame.cursor, stop).ok_or(
                    ParserInvariant::InvalidLookup {
                        token_index: frame.cursor,
                    },
                )?;
                if start == stop {
                    stack.pop();
                    continue;
                }
                let token = &self.tokens[start];
                if matches!(
                    token.kind,
                    CssTokenKind::Semicolon | CssTokenKind::RightCurlyBracket
                ) {
                    frame.cursor = start + 1;
                    continue;
                }
                // CSS Syntax 3 §5.5.3. A custom property may contain arbitrary
                // blocks followed by more components before its own terminator.
                if let CssTokenKind::Ident(name) = &token.kind
                    && let Some(colon) = skip_trivia_until(self.tokens, start + 1, stop)
                    && colon < stop
                    && matches!(self.tokens[colon].kind, CssTokenKind::Colon)
                    && name
                        .resolve(self.input)
                        .and_then(|text| crate::syntax::escape::decode(&text, false))
                        .is_some_and(|name| name.starts_with("--"))
                {
                    let mut cursor = colon + 1;
                    while cursor < stop {
                        if matches!(self.tokens[cursor].kind, CssTokenKind::Semicolon) {
                            cursor += 1;
                            break;
                        }
                        let next = self.next_component_index(cursor, stop)?;
                        self.checked_transition(cursor, next, stop)?;
                        cursor = next;
                    }
                    self.checked_transition(start, cursor, stop)?;
                    frame.cursor = cursor;
                    continue;
                }
                if sheet
                    .rules
                    .len()
                    .checked_add(children.len())
                    .is_none_or(|n| n >= self.options.limits.max_rules)
                    || children.try_reserve(1).is_err()
                {
                    self.stats.hit_limit = true;
                    self.push_diagnostic(
                        DiagnosticSeverity::Error,
                        DiagnosticKind::LimitExceeded,
                        token.span.start,
                        "conditional stylesheet rule limit exceeded",
                    );
                    return Ok(());
                }
                let (rule, next, child) = if let CssTokenKind::AtKeyword(name) = &token.kind {
                    let (at, next, inner) = self.nested_at_rule(start, stop, name.clone())?;
                    let child = inner.filter(|_| group(self.input, &at.name));
                    (CssRule::At(at), next, child)
                } else {
                    match self.consume_qualified_rule(start, stop)? {
                        RuleParseResult::Parsed(rule, next) => (rule, next, None),
                        RuleParseResult::Skipped(next) => {
                            self.checked_transition(start, next, stop)?;
                            frame.cursor = next;
                            continue;
                        }
                        RuleParseResult::End => {
                            stack.pop();
                            continue;
                        }
                    }
                };
                if self.limited() {
                    return Ok(());
                }
                self.checked_transition(start, next, stop)?;
                self.checked_child(
                    match &rule {
                        CssRule::Qualified(q) => q.span,
                        CssRule::At(a) => a.span,
                    },
                    frame.span,
                )?;
                frame.cursor = next;
                let index = children.len();
                children.push(super::super::NestedSyntax {
                    root,
                    parent: frame.parent,
                    rule,
                });
                if let Some(mut inner) = child {
                    inner.parent = Some(index);
                    stack.push(inner);
                }
            }
        }
        Ok(())
    }

    // Child blocks are already retained by the outer authored tree. Keep just
    // their bounds here, so nested groups do not copy all their descendants.
    fn nested_at_rule(
        &mut self,
        start: usize,
        stop: usize,
        name: CssTokenText,
    ) -> ParseStep<(CssAtRule, usize, Option<GroupCursor>)> {
        let mut cursor = start + 1;
        let mut prelude = Vec::new();
        let mut block = None;
        let mut inner = None;
        let mut end = self.tokens[stop].span.start;
        while cursor < stop {
            let token = &self.tokens[cursor];
            match token.kind {
                CssTokenKind::Semicolon => {
                    end = token.span.end;
                    cursor += 1;
                    break;
                }
                CssTokenKind::LeftCurlyBracket => {
                    let boundary = self.boundary(cursor, stop)?;
                    let eof = self.boundaries.eof_index();
                    end = boundary.source_end(self.tokens, eof)?;
                    let span = self.checked_span(token.span.start, end)?;
                    block = Some(CssSimpleBlock {
                        span,
                        kind: crate::syntax::CssBlockKind::Curly,
                        value: Vec::new(),
                        closed: boundary.is_closed(eof),
                    });
                    inner = Some(GroupCursor {
                        cursor: cursor + 1,
                        stop: boundary.stop_index,
                        span,
                        parent: None,
                    });
                    cursor = boundary.next_index(eof);
                    break;
                }
                _ => {
                    if self.selector_prelude_limit_reached(prelude.len(), token.span.start) {
                        cursor = self.recover_after_rule_prelude_limit(cursor, stop)?;
                        break;
                    }
                    let (value, next) = self.consume_component_value(cursor, stop, 0)?;
                    self.checked_transition(cursor, next, stop)?;
                    prelude.push(value);
                    cursor = next;
                }
            }
        }
        let (rule, next) = self.complete_at_rule(start, name, prelude, block, end, cursor)?;
        Ok((rule, next, inner))
    }
}
