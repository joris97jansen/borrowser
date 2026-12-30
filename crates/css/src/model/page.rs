use std::borrow::Cow;

use super::ImportantAnnotation;
use super::entry::{component_list_span, is_trivia, split_important_annotation};
use crate::syntax::{
    CssAtRule, CssBlockKind, CssComponentValue, CssInput, CssSpan, CssTokenKind, CssTokenText,
    escape::decode,
};
use crate::values::CssNumberScalar;

/// Authored page values, independent of the supplied print target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageRule {
    Parsed(Vec<PageBlockItem>),
    Deferred(PageRuleReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageRuleReason {
    UnsupportedSelector,
    ConditionalPlacement,
    MissingBlock,
    UnclosedBlock,
    IncompleteSource,
    StatementLimit { limit: usize },
    ItemStorageUnavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageBlockItem {
    pub span: CssSpan,
    pub kind: PageBlockItemKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageBlockItemKind {
    Declaration {
        value: PageDeclarationValue,
        important: Option<ImportantAnnotation>,
    },
    Ignored(PageIgnoredReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageIgnoredReason {
    UnsupportedMarginBox,
    UnsupportedNestedAtRule,
    MalformedDeclaration,
    UnsupportedProperty,
    UnsupportedValue,
}

/// Numeric values are absolute CSS pixels. Shorthand sides are top, right,
/// bottom and left, in that order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageDeclarationValue {
    Size(PageSize),
    Margins([CssNumberScalar; 4]),
    Margin(PageSide, CssNumberScalar),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageSize {
    Auto,
    Orientation(PageOrientation),
    Paper {
        paper: PagePaper,
        orientation: Option<PageOrientation>,
    },
    Absolute {
        width: CssNumberScalar,
        height: CssNumberScalar,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageOrientation {
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PagePaper {
    A4,
    Letter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageSide {
    Top,
    Right,
    Bottom,
    Left,
}

pub(super) fn parse(
    input: &CssInput,
    rule: &CssAtRule,
    conditional: bool,
    incomplete: bool,
    limit: usize,
) -> PageRule {
    use PageRule::Deferred;
    use PageRuleReason::*;

    if incomplete {
        return Deferred(IncompleteSource);
    }
    if conditional {
        return Deferred(ConditionalPlacement);
    }
    if rule.prelude.iter().any(|value| !is_trivia(value)) {
        return Deferred(UnsupportedSelector);
    }
    let Some(block) = &rule.block else {
        return Deferred(MissingBlock);
    };
    if !block.closed {
        return Deferred(UnclosedBlock);
    }

    let mut remaining = block.value.as_slice();
    let mut items = Vec::new();
    while let Some(start) = remaining
        .iter()
        .position(|value| !is_trivia(value) && !is_semicolon(value))
    {
        if items.len() == limit {
            return Deferred(StatementLimit { limit });
        }
        remaining = &remaining[start..];
        let nested = match &remaining[0] {
            CssComponentValue::PreservedToken(token) => match &token.kind {
                CssTokenKind::AtKeyword(name) => Some(name),
                _ => None,
            },
            _ => None,
        };
        let head = declaration_head(input, remaining);
        let custom = head
            .as_ref()
            .is_some_and(|(name, _)| name.starts_with("--"));
        // A curly component ends a nested at-rule or discarded qualified rule.
        // A custom declaration instead owns every component up to its semicolon
        // or the page end. Nested components are already grouped by syntax.
        let (end, next, ends_at_curly) = remaining
            .iter()
            .enumerate()
            .find_map(|(index, value)| {
                if is_semicolon(value) {
                    Some((index, index + 1, false))
                } else if !custom
                    && matches!(value, CssComponentValue::SimpleBlock(block) if block.kind == CssBlockKind::Curly)
                {
                    Some((index + 1, index + 1, true))
                } else {
                    None
                }
            })
            .unwrap_or((remaining.len(), remaining.len(), false));
        let statement = &remaining[..end];
        let Some(span) = component_list_span(statement) else {
            return Deferred(IncompleteSource);
        };
        if items.try_reserve(1).is_err() {
            return Deferred(ItemStorageUnavailable);
        }
        let kind = if let Some(name) = nested {
            let reason = if identifier(input, name).is_some_and(|name| is_margin_box(&name)) {
                PageIgnoredReason::UnsupportedMarginBox
            } else {
                PageIgnoredReason::UnsupportedNestedAtRule
            };
            PageBlockItemKind::Ignored(reason)
        } else if let Some((name, value_start)) = head.filter(|_| !ends_at_curly) {
            declaration(input, &name, &statement[value_start..])
                .unwrap_or_else(PageBlockItemKind::Ignored)
        } else {
            PageBlockItemKind::Ignored(PageIgnoredReason::MalformedDeclaration)
        };
        items.push(PageBlockItem { span, kind });
        remaining = &remaining[next..];
    }
    PageRule::Parsed(items)
}

fn is_semicolon(value: &CssComponentValue) -> bool {
    matches!(value, CssComponentValue::PreservedToken(token) if token.kind == CssTokenKind::Semicolon)
}

fn is_margin_box(name: &str) -> bool {
    matches!(
        name,
        "top-left-corner"
            | "top-left"
            | "top-center"
            | "top-right"
            | "top-right-corner"
            | "bottom-left-corner"
            | "bottom-left"
            | "bottom-center"
            | "bottom-right"
            | "bottom-right-corner"
            | "left-top"
            | "left-middle"
            | "left-bottom"
            | "right-top"
            | "right-middle"
            | "right-bottom"
    )
}

fn declaration_head<'a>(
    input: &'a CssInput,
    components: &'a [CssComponentValue],
) -> Option<(Cow<'a, str>, usize)> {
    let [CssComponentValue::PreservedToken(property), tail @ ..] = components else {
        return None;
    };
    let CssTokenKind::Ident(name) = &property.kind else {
        return None;
    };
    let colon = tail.iter().position(|value| !is_trivia(value))?;
    if !matches!(&tail[colon], CssComponentValue::PreservedToken(token) if token.kind == CssTokenKind::Colon)
    {
        return None;
    }
    Some((identifier(input, name)?, colon + 2))
}

fn declaration(
    input: &CssInput,
    name: &str,
    value: &[CssComponentValue],
) -> Result<PageBlockItemKind, PageIgnoredReason> {
    use PageDeclarationValue::*;
    use PageIgnoredReason::*;

    let (value, important) = split_important_annotation(input, value, |raw| {
        if raw.contains('\\') {
            decode(raw, false).is_some_and(|name| name.eq_ignore_ascii_case("important"))
        } else {
            raw.eq_ignore_ascii_case("important")
        }
    });
    let mut values = value.iter().filter(|value| !is_trivia(value));
    let value = match name {
        "size" => size(input, values).map(Size),
        "margin" => margins(input, values).map(Margins),
        "margin-top" | "margin-right" | "margin-bottom" | "margin-left" => {
            let side = match name {
                "margin-top" => PageSide::Top,
                "margin-right" => PageSide::Right,
                "margin-bottom" => PageSide::Bottom,
                _ => PageSide::Left,
            };
            match (values.next(), values.next()) {
                (Some(value), None) => length(input, value).map(|px| Margin(side, px)),
                _ => None,
            }
        }
        _ => return Err(UnsupportedProperty),
    }
    .ok_or(UnsupportedValue)?;
    Ok(PageBlockItemKind::Declaration { value, important })
}

fn size<'a>(
    input: &'a CssInput,
    mut values: impl Iterator<Item = &'a CssComponentValue>,
) -> Option<PageSize> {
    let first = values.next()?;
    let second = values.next();
    if values.next().is_some() {
        return None;
    }
    if let Some(first) = keyword(input, first) {
        return match second {
            None if first == "auto" => Some(PageSize::Auto),
            None => orientation(&first).map(PageSize::Orientation).or_else(|| {
                paper(&first).map(|paper| PageSize::Paper {
                    paper,
                    orientation: None,
                })
            }),
            Some(second) => {
                let second = keyword(input, second)?;
                let (paper, orientation) = paper(&first)
                    .zip(orientation(&second))
                    .or_else(|| paper(&second).zip(orientation(&first)))?;
                Some(PageSize::Paper {
                    paper,
                    orientation: Some(orientation),
                })
            }
        };
    }
    let width = length(input, first)?;
    let height = match second {
        Some(second) => length(input, second)?,
        None => width,
    };
    (width.get() >= 0.0 && height.get() >= 0.0).then_some(PageSize::Absolute { width, height })
}

fn margins<'a>(
    input: &CssInput,
    values: impl Iterator<Item = &'a CssComponentValue>,
) -> Option<[CssNumberScalar; 4]> {
    let mut lengths = values.map(|value| length(input, value));
    let top = lengths.next()??;
    let right = lengths.next().unwrap_or(Some(top))?;
    let bottom = lengths.next().unwrap_or(Some(top))?;
    let left = lengths.next().unwrap_or(Some(right))?;
    lengths
        .next()
        .is_none()
        .then_some([top, right, bottom, left])
}

fn paper(keyword: &str) -> Option<PagePaper> {
    match keyword {
        "a4" => Some(PagePaper::A4),
        "letter" => Some(PagePaper::Letter),
        _ => None,
    }
}

fn orientation(keyword: &str) -> Option<PageOrientation> {
    match keyword {
        "portrait" => Some(PageOrientation::Portrait),
        "landscape" => Some(PageOrientation::Landscape),
        _ => None,
    }
}

fn keyword<'a>(input: &'a CssInput, value: &'a CssComponentValue) -> Option<Cow<'a, str>> {
    let CssComponentValue::PreservedToken(token) = value else {
        return None;
    };
    let CssTokenKind::Ident(text) = &token.kind else {
        return None;
    };
    identifier(input, text)
}

fn identifier<'a>(input: &'a CssInput, text: &'a CssTokenText) -> Option<Cow<'a, str>> {
    let mut value = text.resolve(input)?;
    if value.contains('\\') {
        value = Cow::Owned(decode(&value, false)?);
    }
    if value.bytes().any(|byte| byte.is_ascii_uppercase()) {
        value.to_mut().make_ascii_lowercase();
    }
    Some(value)
}

fn length(input: &CssInput, value: &CssComponentValue) -> Option<CssNumberScalar> {
    let CssComponentValue::PreservedToken(token) = value else {
        return None;
    };
    let (number, scale, unitless) = match &token.kind {
        CssTokenKind::Number(number) => (number, 1.0, true),
        CssTokenKind::Dimension(dimension) => {
            let unit = identifier(input, &dimension.unit)?;
            let scale = match unit.as_ref() {
                "px" => 1.0,
                "in" => 96.0,
                "cm" => 96.0 / 2.54,
                "mm" => 96.0 / 25.4,
                "q" => 96.0 / 101.6,
                "pt" => 96.0 / 72.0,
                "pc" => 96.0 / 6.0,
                _ => return None,
            };
            (&dimension.number, scale, false)
        }
        _ => return None,
    };
    let repr = number.repr.resolve(input)?;
    let value = repr.parse::<f64>().ok()?;
    if unitless && value != 0.0 {
        return None;
    }
    let px = value * scale;
    if px == 0.0 {
        // A nonzero mantissa that underflowed during parsing or scaling
        // cannot stand in for literal zero.
        if repr
            .bytes()
            .take_while(|byte| !matches!(byte, b'e' | b'E'))
            .any(|byte| matches!(byte, b'1'..=b'9'))
        {
            return None;
        }
        return CssNumberScalar::new(0.0);
    }
    CssNumberScalar::new(px)
}
