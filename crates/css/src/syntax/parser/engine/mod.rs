mod components;
mod declarations;
mod recovery;
mod rules;
mod state;

use super::super::input::CssSpan;
use super::super::token::CssToken;
use super::model::{CssDeclaration, CssDeclarationBlock, CssFunction, CssRule, CssSimpleBlock};

pub(super) use self::state::StylesheetParser;

pub(super) type ParseStep<T> = Result<T, ParserInvariant>;

#[derive(Debug)]
pub(super) enum ParserInvariant {
    InvalidLookup {
        token_index: usize,
    },
    NoProgress {
        cursor: usize,
        next: usize,
    },
    ParentEscape {
        start: usize,
        next: usize,
        parent_stop: usize,
    },
    ChildSpanEscape {
        child: CssSpan,
        parent: CssSpan,
    },
    InvalidSpan {
        start: usize,
        end: usize,
    },
}

impl ParserInvariant {
    pub(super) fn detail(&self) -> String {
        match self {
            Self::InvalidLookup { token_index } => format!("invalid token lookup at {token_index}"),
            Self::NoProgress { cursor, next } => {
                format!("cursor did not progress from {cursor} to {next}")
            }
            Self::ParentEscape {
                start,
                next,
                parent_stop,
            } => {
                format!("component at {start} advanced to {next} beyond parent stop {parent_stop}")
            }
            Self::ChildSpanEscape { child, parent } => {
                format!("child span {child:?} escapes parent span {parent:?}")
            }
            Self::InvalidSpan { start, end } => format!("invalid source span {start}..{end}"),
        }
    }

    pub(super) fn byte_offset(&self, tokens: &[CssToken], input_bytes: usize) -> usize {
        let token_index = match *self {
            Self::InvalidLookup { token_index } => token_index,
            Self::NoProgress { cursor, .. } => cursor,
            Self::ParentEscape { start, .. } => start,
            Self::ChildSpanEscape { child, .. } => return child.start.min(input_bytes),
            Self::InvalidSpan { start, .. } => return start.min(input_bytes),
        };
        tokens
            .get(token_index)
            .map_or(input_bytes, |token| token.span.start)
    }
}

enum RuleParseResult {
    Parsed(CssRule, usize),
    Skipped(usize),
    End,
}

enum DeclarationResult {
    Parsed(CssDeclaration, usize),
    Skipped(usize),
    End,
}

struct ConsumedDeclarationBlock {
    block: CssDeclarationBlock,
    next_index: usize,
    closed: bool,
}

struct ConsumedSimpleBlock {
    block: CssSimpleBlock,
    next_index: usize,
    closed: bool,
}

struct ConsumedFunction {
    function: CssFunction,
    next_index: usize,
}

pub(crate) type GroupPredicate = fn(&crate::syntax::CssInput, &crate::syntax::CssTokenText) -> bool;
