use css::ComputedStyle;

use crate::{
    LayoutBox, Rectangle, SizeResolutionReason, TextMeasurer, float::coordinate,
    multicol::ColumnFlow,
};

use super::super::options::InlineLayoutOptions;
use super::super::tokens::{InlineToken, collect_inline_tokens_for_block_layout};
use super::super::types::{AdvanceRect, LineBox, PaintRect};
use super::state::{InlineLayoutEngine, LineOutput};

// Inline layout pipeline facade used by painting and hit-testing.
pub fn layout_inline_for_paint<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    rect: Rectangle,
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
) -> Vec<LineBox<'style_tree, 'dom>> {
    layout_for_paint(measurer, rect, block, LineOutput::All)
}

/// Text and atomic fragments for consumers that paint or hit-test only that
/// content. Ordinary inline edges and metrics still affect their placement.
pub fn layout_inline_content_for_paint<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    rect: Rectangle,
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
) -> Vec<LineBox<'style_tree, 'dom>> {
    layout_for_paint(measurer, rect, block, LineOutput::Content)
}

/// Project the formatting host's lines from its visual content rectangle. Include
/// text, atomic inlines and ordinary inline slices with backgrounds or borders.
pub fn layout_inline_paint_fragments<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
) -> Vec<LineBox<'style_tree, 'dom>> {
    placed_document_lines(measurer, block, LineOutput::Paint)
}

/// Project line placement with every ordinary inline slice, including those
/// without a background or border.
pub(crate) fn layout_document_fragments<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
) -> Vec<LineBox<'style_tree, 'dom>> {
    placed_document_lines(measurer, block, LineOutput::All)
}

fn placed_document_lines<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
    output: LineOutput,
) -> Vec<LineBox<'style_tree, 'dom>> {
    if !block.establishes_inline_formatting_context()
        || block.used_content_size.is_none()
        || block.flow_border_box().is_none()
    {
        return Vec::new();
    }
    layout_for_paint(measurer, block.visual_content_rect(), block, output)
}

fn layout_for_paint<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    rect: Rectangle,
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
    output: LineOutput,
) -> Vec<LineBox<'style_tree, 'dom>> {
    if let Some(columns) = &block.column_layout
        && matches!(columns.flow, ColumnFlow::Lines)
    {
        let mut lines = local_column_lines(measurer, block, columns.geometry.width.get(), output);
        for (index, column) in columns.columns.iter().enumerate() {
            let x = f64::from(rect.x) + columns.geometry.inline_offset(index);
            let y = f64::from(rect.y) - column.flow_origin;
            for line in lines
                .iter_mut()
                .skip(column.units.start)
                .take(column.units.len())
            {
                let place = |rect: Rectangle| Rectangle {
                    x: coordinate(x + f64::from(rect.x)),
                    y: coordinate(y + f64::from(rect.y)),
                    ..rect
                };
                line.rect = place(line.rect);
                line.baseline = coordinate(y + f64::from(line.baseline));
                for fragment in &mut line.fragments {
                    fragment.advance_rect = AdvanceRect::new(place(fragment.advance_rect.rect()));
                    fragment.paint_rect = PaintRect::new(place(fragment.paint_rect.rect()));
                    fragment.baseline = coordinate(y + f64::from(fragment.baseline));
                }
            }
        }
        return lines;
    }

    // A definite height limits atomic placement, while the overflow
    // policy clips positioned text and ordinary inline slices in Paint.
    // Grid stretch sets the box height, while its inline content still
    // produces fragments that can overflow the item and reach Paint.
    let can_overflow = block.used_content_size.is_some_and(|size| {
        let block = size.block();
        block.is_natural_block_size()
            || block.preferred_reason() == SizeResolutionReason::GridStretch
    });
    layout_document_lines(
        measurer,
        rect,
        block,
        (!can_overflow).then_some(rect.height),
        output,
    )
}

pub(in crate::inline) fn column_measurement_lines<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
    width: f32,
) -> Vec<LineBox<'style_tree, 'dom>> {
    local_column_lines(measurer, block, width, LineOutput::Content)
}

fn local_column_lines<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
    width: f32,
    output: LineOutput,
) -> Vec<LineBox<'style_tree, 'dom>> {
    let mut engine = column_line_engine(measurer, block.style, width);
    engine.output = output;
    let decorations = matches!(output, LineOutput::All | LineOutput::Paint).then_some(measurer);
    let tokens = collect_inline_tokens_for_block_layout(block, decorations);
    engine.layout(tokens).lines
}

fn column_line_engine<'m, 'style_tree, 'dom>(
    measurer: &'m dyn TextMeasurer,
    style: &'style_tree ComputedStyle,
    width: f32,
) -> InlineLayoutEngine<'m, 'style_tree, 'dom> {
    let rect = Rectangle {
        x: 0.0,
        y: 0.0,
        width,
        height: 0.0,
    };
    // A column starts at its content edge. The legacy document inset would
    // otherwise appear at the start of the unbroken stream only.
    let options = InlineLayoutOptions {
        padding: 0.0,
        ..InlineLayoutOptions::html_defaults()
    };
    InlineLayoutEngine::for_document_with_options(measurer, rect, style, None, options)
}

pub(in crate::inline) fn layout_document_debug_lines<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    rect: Rectangle,
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
) -> Vec<LineBox<'style_tree, 'dom>> {
    if block.column_layout.is_some() {
        return layout_for_paint(measurer, rect, block, LineOutput::All);
    }
    layout_document_lines(measurer, rect, block, None, LineOutput::All)
}

pub(in crate::inline) fn layout_document_break_trace(
    measurer: &dyn TextMeasurer,
    rect: Rectangle,
    block: &LayoutBox<'_, '_>,
) -> String {
    let tokens = collect_inline_tokens_for_block_layout(block, None);
    let mut engine = match &block.column_layout {
        Some(columns) => column_line_engine(measurer, block.style, columns.geometry.width.get()),
        None => document_engine(measurer, rect, block, None, LineOutput::All),
    };
    engine.break_trace = Some(String::new());
    engine
        .layout(tokens)
        .break_trace
        .expect("enabled break trace")
}

fn layout_document_lines<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    rect: Rectangle,
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
    height: Option<f32>,
    output: LineOutput,
) -> Vec<LineBox<'style_tree, 'dom>> {
    let tokens = collect_inline_tokens_for_block_layout(block, Some(measurer));
    if tokens.is_empty() {
        return Vec::new();
    }

    document_engine(measurer, rect, block, height, output)
        .layout(tokens)
        .lines
}

fn document_engine<'m, 'style_tree, 'dom>(
    measurer: &'m dyn TextMeasurer,
    rect: Rectangle,
    block: &'style_tree LayoutBox<'style_tree, 'dom>,
    height: Option<f32>,
    output: LineOutput,
) -> InlineLayoutEngine<'m, 'style_tree, 'dom>
where
    'style_tree: 'm,
{
    let mut engine = InlineLayoutEngine::for_document(measurer, rect, block.style, height);
    engine.output = output;
    engine.line_floats = block
        .line_floats
        .as_deref()
        .map_or_else(Default::default, crate::float::InlineFloatAreas::exclusions);
    engine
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
    line_floats: crate::float::FloatExclusions<'_>,
) -> (f32, Option<f32>) {
    let mut engine = InlineLayoutEngine::for_document(measurer, rect, block_style, None);
    engine.output = LineOutput::Height;
    engine.line_floats = line_floats;
    let layout = engine.layout(tokens);
    (layout.measured_height, layout.first_baseline)
}
