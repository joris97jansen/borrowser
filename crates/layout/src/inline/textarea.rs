use css::ComputedStyle;

use crate::{Rectangle, TextMeasurer};

use super::engine::layout_tokens_with_options;
use super::items::InlineTextItem;
use super::options::InlineLayoutOptions;
use super::tokens::{InlineContext, InlineToken};
use super::types::LineBox;

/// Layout pre-wrapped text for `<textarea>` painting/editing.
///
/// This preserves:
/// - explicit `\n` line breaks (as hard breaks)
/// - sequences of spaces (no collapsing)
/// - leading spaces on a line
///
/// The returned line boxes are synthetic text-control fragments, not DOM-backed
/// inline fragments from the document layout tree. They borrow the computed
/// style used for painting, but carry no borrowed DOM nodes, so the DOM
/// lifetime parameter on `LineBox` is `\'static` here by construction.
pub fn layout_textarea_value_for_paint<'style_tree>(
    measurer: &dyn TextMeasurer,
    rect: Rectangle,
    style: &'style_tree ComputedStyle,
    value: &str,
) -> Vec<LineBox<'style_tree, 'static>> {
    let tokens = tokenize_textarea_value(value, style);
    layout_tokens_with_options(
        measurer,
        rect,
        style,
        tokens,
        InlineLayoutOptions {
            padding: 0.0,
            preserve_leading_spaces: true,
            preserve_empty_lines: true,
            break_long_words: true,
        },
    )
}

fn tokenize_textarea_value<'style_tree>(
    value: &str,
    style: &'style_tree ComputedStyle,
) -> Vec<InlineToken<'style_tree, 'static>> {
    let mut tokens = Vec::new();
    let token = |item, start, end| {
        InlineToken::from_text_item(item, style, InlineContext::default(), Some((start, end)))
    };

    let mut start = 0;
    let mut separators = value.match_indices(['\n', '\r', ' ', '\t']).peekable();
    while let Some((index, separator)) = separators.next() {
        if start < index {
            tokens.push(token(
                InlineTextItem::Run(&value[start..index]),
                start,
                index,
            ));
        }
        let mut end = index + 1;
        let item = match separator {
            "\r" => {
                if separators.next_if_eq(&(end, "\n")).is_some() {
                    end += 1;
                }
                InlineTextItem::ForcedBreak
            }
            "\n" => InlineTextItem::ForcedBreak,
            _ => InlineTextItem::Space,
        };
        tokens.push(token(item, index, end));
        start = end;
    }
    if start < value.len() {
        tokens.push(token(
            InlineTextItem::Run(&value[start..]),
            start,
            value.len(),
        ));
    }
    tokens
}
