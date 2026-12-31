use crate::flex::input::FlexFormattingContext;
use crate::replaced::length::Range as ImageRange;
use crate::replaced::size::intrinsic_image;
use crate::text::is_html_ascii_whitespace;
use ::text::runs::TextRun;
use css::{ComputedStyle, Length};
use html::Node;

use crate::{
    AspectRatio, AvailableSize, AxisStyleSizeInput, BlockFormattingParticipation, BoxKind,
    ConstraintSpace, CssPx, DisplayBoxBehavior, IntrinsicSizes, LayoutBox, NormalFlowSizingMode,
    ReplacedKind, SizeResolutionInput, StylePreferredSize, StyleSizeInputs, TextMeasurer,
    resolve_normal_flow_inline_size,
};

use super::geometry::InlineEdge;
use super::items::{InlineFormattingContext, InlineItemKind};
use super::progress::Progress;
use super::runs::{RunItem, document_runs};
use super::{button::button_label_from_layout, dom_attrs::get_attr};

#[derive(Clone, Copy, Debug, PartialEq)]
struct InlineContributions {
    min_content: CssPx,
    max_content: CssPx,
}

impl InlineContributions {
    const ZERO: Self = Self {
        min_content: CssPx::ZERO,
        max_content: CssPx::ZERO,
    };

    fn new(min_content: CssPx, max_content: CssPx) -> Self {
        debug_assert!(max_content >= min_content);
        Self {
            min_content,
            max_content,
        }
    }

    fn from_unbreakable(width: CssPx) -> Self {
        Self::new(width, width)
    }

    fn max_with(self, other: Self) -> Self {
        Self::new(
            css_px_max(self.min_content, other.min_content),
            css_px_max(self.max_content, other.max_content),
        )
    }
}

pub(crate) fn intrinsic_sizes_for_layout_box(
    measurer: &dyn TextMeasurer,
    node: &LayoutBox<'_, '_>,
) -> (IntrinsicSizes, ImageRange) {
    if node.is_image() {
        let size = intrinsic_image(node);
        let width = size.inline.content().value();
        let ratio = size
            .ratio
            .and_then(|(_, [w, h])| AspectRatio::new(w as f32 / h as f32));
        let sizes = IntrinsicSizes::new(
            width,
            width,
            Some(width),
            Some(size.block.content().value()),
            ratio,
        )
        .expect("atomic image min and max contributions are equal");
        return (sizes, size.range);
    }
    let sizes = match intrinsic_contributions_for_layout_box(measurer, node) {
        InlineContributions::ZERO => IntrinsicSizes::zero(),
        contributions => IntrinsicSizes::new(
            contributions.min_content,
            contributions.max_content,
            Some(contributions.max_content),
            intrinsic_preferred_block_size(measurer, node),
            None,
        )
        .expect("intrinsic contribution builder preserves min <= max"),
    };
    (sizes, ImageRange::default())
}

fn intrinsic_contributions_for_layout_box(
    measurer: &dyn TextMeasurer,
    node: &LayoutBox<'_, '_>,
) -> InlineContributions {
    match node.node.node {
        Node::Text { text, .. } => text_intrinsic_contributions(measurer, text, node.style),
        Node::Comment { .. } | Node::ProcessingInstruction { .. } | Node::DocumentType { .. } => {
            InlineContributions::ZERO
        }
        Node::Document { .. } | Node::Element { .. } => {
            if node.is_image() {
                return InlineContributions::from_unbreakable(
                    intrinsic_image(node).inline.content().value(),
                );
            }
            if matches!(node.kind, BoxKind::ReplacedInline) {
                return replaced_intrinsic_contributions(measurer, node);
            }

            if node.kind == BoxKind::InlineBlock
                && node.display_behavior() == DisplayBoxBehavior::FlexContainer
            {
                return inline_flex_row_contributions(measurer, node);
            }

            let inline = InlineFormattingContext::collect(node)
                .map_or(InlineContributions::ZERO, |context| {
                    inline_formatting_context_intrinsic_contributions(measurer, context)
                });

            let block_children = node
                .children
                .iter()
                .filter(|child| {
                    child.flow_participation().contributes_to_parent_flow()
                        && !participates_in_parent_inline_flow(child)
                })
                .fold(InlineContributions::ZERO, |acc, child| {
                    acc.max_with(outer_intrinsic_contribution(measurer, child))
                });

            inline.max_with(block_children)
        }
    }
}

/// Intrinsic widths of the current single-row geometry for an atomic
/// inline flex container. Both widths measure the same generated item row.
fn inline_flex_row_contributions(
    measurer: &dyn TextMeasurer,
    node: &LayoutBox<'_, '_>,
) -> InlineContributions {
    let context = FlexFormattingContext::collect(node);
    let gutters = f64::from(context.resolve_row_item_gap(None).get())
        * context.items.len().saturating_sub(1) as f64;
    let mut min = gutters;
    let mut max = gutters;
    for input in &context.items {
        let item = &node.children[input.source_index];
        let [min_border, max_border] = flex_item_intrinsic_border_widths(measurer, item);
        let margins = item.flow_margins();
        let outer_edges =
            f64::from(margins.inline_start().get()) + f64::from(margins.inline_end().get());
        min += f64::from(min_border.get()) + outer_edges;
        max += f64::from(max_border.get()) + outer_edges;
    }
    InlineContributions::new(CssPx::saturating(min as f32), CssPx::saturating(max as f32))
}

fn flex_item_intrinsic_border_widths(
    measurer: &dyn TextMeasurer,
    item: &LayoutBox<'_, '_>,
) -> [CssPx; 2] {
    if item.is_image() {
        return [intrinsic_image(item).inline.border(); 2];
    }

    let mut style = if item.is_anonymous() {
        StyleSizeInputs::auto_zero()
    } else {
        StyleSizeInputs::from_computed_style(item.style)
            .expect("computed style must materialize deterministic sizing inputs")
    };
    let axis = style.inline();
    if matches!(axis.preferred(), StylePreferredSize::Percentage(_)) {
        // The child's percent width depends on the very contribution being measured.
        let inline = AxisStyleSizeInput::new(StylePreferredSize::Auto, axis.min(), axis.max());
        style = StyleSizeInputs::new(inline, style.block(), style.box_metrics());
    }

    let constraints =
        ConstraintSpace::new(None, AvailableSize::Indefinite, AvailableSize::Indefinite);
    let contributions = intrinsic_contributions_for_layout_box(measurer, item);
    [contributions.min_content, contributions.max_content].map(|width| {
        let intrinsic = IntrinsicSizes::new(width, width, Some(width), None, None)
            .expect("min and max are equal in a single intrinsic measurement");
        let input = SizeResolutionInput::new(constraints, style, intrinsic);
        resolve_normal_flow_inline_size(input, NormalFlowSizingMode::FlexItemMainAxis).border()
    })
}

fn inline_formatting_context_intrinsic_contributions(
    measurer: &dyn TextMeasurer,
    context: InlineFormattingContext<'_, '_>,
) -> InlineContributions {
    let mut kinds = Vec::new();
    let mut advances = Vec::new();
    for item in context.items {
        let source = item.source;
        let (kind, advance) = match item.kind {
            InlineItemKind::Text { run, .. } => {
                let width = non_negative_run_measure(measurer, run);
                (
                    RunItem::Word,
                    IntrinsicAdvance::Size {
                        min: width,
                        max: width,
                    },
                )
            }
            InlineItemKind::Space { .. } => (
                RunItem::Space,
                IntrinsicAdvance::Size {
                    min: 0.0,
                    max: non_negative_run_measure(
                        measurer,
                        TextRun {
                            text: " ",
                            style: source.style,
                        },
                    ),
                },
            ),
            InlineItemKind::AtomicInline | InlineItemKind::Replaced(_) => {
                let contribution = outer_intrinsic_contribution(measurer, source);
                (
                    RunItem::Atomic,
                    IntrinsicAdvance::Size {
                        min: contribution.min_content.get(),
                        max: contribution.max_content.get(),
                    },
                )
            }
            InlineItemKind::ForcedBreak => (
                RunItem::ForcedBreak,
                IntrinsicAdvance::Size { min: 0.0, max: 0.0 },
            ),
            InlineItemKind::BoxStart => (
                RunItem::Start,
                IntrinsicAdvance::Edge(InlineEdge::start(source.box_metrics())),
            ),
            InlineItemKind::BoxEnd => (
                RunItem::End,
                IntrinsicAdvance::Edge(InlineEdge::end(source.box_metrics())),
            ),
            InlineItemKind::Unsupported => continue,
        };
        kinds.push(kind);
        advances.push(advance);
    }

    let runs = document_runs(&kinds);
    let mut min_content = 0.0f32;
    let mut max_content = 0.0f32;
    let mut line_start = 0;
    for (index, run) in runs.iter().enumerate() {
        let end = runs
            .get(index + 1)
            .map_or(advances.len(), |next| next.split);
        min_content = min_content.max(sum_advances(&advances[run.split..end], |min, _| min));
        if run.forced || index + 1 == runs.len() {
            max_content = max_content.max(sum_advances(&advances[line_start..end], |_, max| max));
            line_start = end;
        }
    }

    InlineContributions::new(
        CssPx::saturating(min_content),
        CssPx::saturating(max_content.max(min_content)),
    )
}

enum IntrinsicAdvance {
    Edge(InlineEdge),
    Size { min: f32, max: f32 },
}

fn sum_advances(advances: &[IntrinsicAdvance], size: impl Fn(f32, f32) -> f32) -> f32 {
    advances
        .iter()
        .fold(Progress::default(), |total, advance| match *advance {
            IntrinsicAdvance::Edge(edge) => edge.widths().into_iter().fold(total, Progress::plus),
            IntrinsicAdvance::Size { min, max } => total.plus(size(min, max)),
        })
        .px()
}

#[derive(Default)]
struct InlineContributionCollector {
    max_content: f32,
    min_content: f32,
    line: f32,
    word: f32,
}

impl InlineContributionCollector {
    fn push_run(&mut self, measurer: &dyn TextMeasurer, text: &str, style: &ComputedStyle) {
        let width = non_negative_run_measure(measurer, TextRun { text, style });
        self.line += width;
        self.word += width;
        self.min_content = self.min_content.max(self.word);
    }

    fn push_space(&mut self, measurer: &dyn TextMeasurer, style: &ComputedStyle) {
        self.line += non_negative_run_measure(measurer, TextRun { text: " ", style });
        self.word = 0.0;
    }

    fn finish_line(&mut self) {
        self.max_content = self.max_content.max(self.line);
        self.line = 0.0;
        self.word = 0.0;
    }

    fn finish(mut self) -> InlineContributions {
        self.finish_line();
        InlineContributions::new(
            CssPx::saturating(self.min_content),
            CssPx::saturating(self.max_content.max(self.min_content)),
        )
    }
}

fn text_intrinsic_contributions(
    measurer: &dyn TextMeasurer,
    text: &str,
    style: &ComputedStyle,
) -> InlineContributions {
    let mut collector = InlineContributionCollector::default();
    let mut runs = text
        .split(is_html_ascii_whitespace)
        .filter(|run| !run.is_empty())
        .peekable();
    while let Some(run) = runs.next() {
        collector.push_run(measurer, run, style);
        if runs.peek().is_some() {
            collector.push_space(measurer, style);
        }
    }
    collector.finish()
}

fn outer_intrinsic_contribution(
    measurer: &dyn TextMeasurer,
    node: &LayoutBox<'_, '_>,
) -> InlineContributions {
    let margins = node.flow_margins();
    if node.is_image() {
        let border = intrinsic_image(node).inline.border();
        let outer = crate::replaced::length::image_outer_size(
            border.get(),
            margins.inline_start().get().max(0.0),
            margins.inline_end().get().max(0.0),
        );
        return InlineContributions::from_unbreakable(css_px(outer));
    }

    let content = intrinsic_contributions_for_layout_box(measurer, node);
    let metrics = node.box_metrics();
    let horizontal_edges =
        metrics.padding_left + metrics.padding_right + margins.positive_inline_sum().get();
    let edges = css_px(horizontal_edges);

    InlineContributions::new(
        css_px_sum(content.min_content, edges),
        css_px_sum(content.max_content, edges),
    )
}

fn replaced_intrinsic_contributions(
    measurer: &dyn TextMeasurer,
    node: &LayoutBox<'_, '_>,
) -> InlineContributions {
    let kind = node
        .replaced
        .expect("ReplacedInline layout box must carry replaced kind");
    let width = match kind {
        ReplacedKind::Img => intrinsic_image(node).inline.content().value().get(),
        ReplacedKind::InputText => {
            let size_chars = get_attr(node.node.node, "size")
                .and_then(|s| s.trim().parse::<u32>().ok())
                .filter(|n| *n > 0)
                .unwrap_or(20);
            let avg_char_w = non_negative_measure(measurer, "0", node.style).max(4.0);
            (size_chars as f32) * avg_char_w + 8.0
        }
        ReplacedKind::TextArea => {
            let cols = get_attr(node.node.node, "cols")
                .and_then(|s| s.trim().parse::<u32>().ok())
                .filter(|n| *n > 0)
                .unwrap_or(20);
            let avg_char_w = non_negative_measure(measurer, "0", node.style).max(4.0);
            (cols as f32) * avg_char_w + 8.0
        }
        ReplacedKind::InputCheckbox | ReplacedKind::InputRadio => {
            let Length::Px(font_px) = node.style.font_size();
            font_px.max(12.0)
        }
        ReplacedKind::Button => {
            let label = button_label_from_layout(node);
            let text_w = non_negative_measure(measurer, &label, node.style);
            // UA-like internal control chrome, not author CSS padding. CSS
            // padding is applied later by the content-box sizing model.
            (text_w + 18.0).max(24.0)
        }
    };

    InlineContributions::from_unbreakable(css_px(width))
}

fn intrinsic_preferred_block_size(
    measurer: &dyn TextMeasurer,
    node: &LayoutBox<'_, '_>,
) -> Option<CssPx> {
    match node.node.node {
        Node::Text { text, .. } if !text.is_empty() => {
            Some(css_px(non_negative_line_height(measurer, node.style)))
        }
        Node::Element { .. } if matches!(node.kind, BoxKind::ReplacedInline) => {
            replaced_preferred_block_size(measurer, node)
        }
        _ => None,
    }
}

fn replaced_preferred_block_size(
    measurer: &dyn TextMeasurer,
    node: &LayoutBox<'_, '_>,
) -> Option<CssPx> {
    let kind = node
        .replaced
        .expect("ReplacedInline layout box must carry replaced kind");
    let height = match kind {
        ReplacedKind::Img => Some(intrinsic_image(node).block.content().value().get()),
        ReplacedKind::InputText => Some(non_negative_line_height(measurer, node.style).max(18.0)),
        ReplacedKind::TextArea => {
            let rows = get_attr(node.node.node, "rows")
                .and_then(|s| s.trim().parse::<u32>().ok())
                .filter(|n| *n > 0)
                .unwrap_or(2);
            Some(((rows as f32) * non_negative_line_height(measurer, node.style)).max(36.0))
        }
        ReplacedKind::InputCheckbox | ReplacedKind::InputRadio => {
            let Length::Px(font_px) = node.style.font_size();
            Some(font_px.max(12.0))
        }
        ReplacedKind::Button => {
            // UA-like internal control chrome, not author CSS padding.
            Some((non_negative_line_height(measurer, node.style) + 10.0).max(18.0))
        }
    };

    height.map(css_px)
}

fn participates_in_parent_inline_flow(node: &LayoutBox<'_, '_>) -> bool {
    matches!(
        node.block_formatting_participation(),
        BlockFormattingParticipation::InlineLevel | BlockFormattingParticipation::AtomicInline
    )
}

fn non_negative_measure(measurer: &dyn TextMeasurer, text: &str, style: &ComputedStyle) -> f32 {
    non_negative_advance(measurer.measure(text, style))
}

fn non_negative_run_measure(measurer: &dyn TextMeasurer, run: TextRun<'_, '_>) -> f32 {
    non_negative_advance(measurer.measure_run(run.shaping_run()))
}

fn non_negative_advance(width: f32) -> f32 {
    if width.is_finite() && width > 0.0 {
        width
    } else {
        0.0
    }
}

fn non_negative_line_height(measurer: &dyn TextMeasurer, style: &ComputedStyle) -> f32 {
    let height = crate::used_line_height(measurer, style);
    if height.is_finite() && height > 0.0 {
        height
    } else {
        0.0
    }
}

fn css_px(value: f32) -> CssPx {
    let value = if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    };
    CssPx::new(value).expect("normalized intrinsic measurement is non-negative finite CSS px")
}

fn css_px_sum(a: CssPx, b: CssPx) -> CssPx {
    CssPx::new(a.get() + b.get()).expect("sum of finite non-negative CSS px values is valid")
}

fn css_px_max(a: CssPx, b: CssPx) -> CssPx {
    if a >= b { a } else { b }
}
