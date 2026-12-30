use css::ComputedStyle;

use crate::{LayoutBox, Rectangle, TextMeasurer};

use super::super::options::InlineLayoutOptions;
use super::super::tokens::{InlineToken, collect_inline_tokens_for_block_layout_for_paint};
use super::super::types::LineBox;
use super::state::InlineLayoutEngine;

// Inline layout pipeline facade used by painting and hit-testing.
pub fn layout_inline_for_paint<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    rect: Rectangle,
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
) -> Vec<LineBox<'style_tree, 'dom>> {
    let natural = block
        .used_content_size
        .is_some_and(|size| size.block().is_natural_block_size());
    layout_document_lines(measurer, rect, block, (!natural).then_some(rect.height))
}

pub(in crate::inline) fn layout_document_lines<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    rect: Rectangle,
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
    height: Option<f32>,
) -> Vec<LineBox<'style_tree, 'dom>> {
    let tokens = collect_inline_tokens_for_block_layout_for_paint(block);
    if tokens.is_empty() {
        return Vec::new();
    }

    InlineLayoutEngine::for_document(measurer, rect, block.style, height)
        .layout(tokens)
        .lines
}

#[cfg(test)]
pub(crate) fn layout_tokens<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    rect: Rectangle,
    block_style: &'style_tree ComputedStyle,
    tokens: Vec<InlineToken<'style_tree, 'dom>>,
) -> Vec<LineBox<'style_tree, 'dom>> {
    InlineLayoutEngine::for_document(measurer, rect, block_style, Some(rect.height))
        .layout(tokens)
        .lines
}

pub(crate) fn layout_tokens_with_options<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    rect: Rectangle,
    block_style: &'style_tree ComputedStyle,
    tokens: Vec<InlineToken<'style_tree, 'dom>>,
    options: InlineLayoutOptions,
) -> Vec<LineBox<'style_tree, 'dom>> {
    let engine = InlineLayoutEngine::new(measurer, rect, block_style, options, Some(rect.height));
    engine.layout(tokens).lines
}

pub(crate) fn measure_document_lines<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    rect: Rectangle,
    block_style: &'style_tree ComputedStyle,
    tokens: Vec<InlineToken<'style_tree, 'dom>>,
) -> f32 {
    let engine = InlineLayoutEngine::for_document(measurer, rect, block_style, None);
    engine.layout(tokens).measured_height
}
