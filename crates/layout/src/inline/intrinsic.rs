use crate::flex::{
    input::{FlexFormattingContext, FlexItem, length_basis, resolve_gap},
    lines::gutters,
};
use crate::grid::sizing::{Contribution, SizingSpace, TrackItem, takes_content_minimum};
use crate::replaced::length::Range as ImageRange;
use crate::replaced::size::{flex_image_basis, image_space, intrinsic_image};
use crate::sizing::axis_constraints;
use ::text::runs::TextRun;
use css::{
    ComputedStyle, Length,
    values::{FlexBasis, IntrinsicSizeKeyword, WhiteSpace},
};
use html::Node;

use crate::{
    AspectRatio, AvailableSize, BlockFormattingParticipation, BoxKind, CssPx, DisplayBoxBehavior,
    IntrinsicSizes, LayoutBox, ReplacedKind, SizeAxis, StyleMinimumSize, StylePreferredSize,
    TextMeasurer,
};

use super::breaks::{SoftBreak, prepare, visible_text};
use super::geometry::InlineEdge;
use super::items::{InlineFormattingContext, InlineItem, InlineItemKind, collect_text};
use super::progress::{FittingAdvance, Progress};
use super::runs::{PreservedSpace, RunItem, document_runs};
use super::whitespace::allows_wrap;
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
    let sizes = match intrinsic_contributions_for_layout_box(measurer, node, 0.0) {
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

pub(super) fn intrinsic_table_part_widths(
    measurer: &dyn TextMeasurer,
    node: &LayoutBox<'_, '_>,
) -> [CssPx; 2] {
    // At its preferred width a cell or caption must have room for the line
    // advances and the existing insets used by normal-flow line layout.
    let widths =
        intrinsic_contributions_for_layout_box(measurer, node, super::options::INLINE_PADDING);
    [widths.min_content, widths.max_content]
}

fn intrinsic_contributions_for_layout_box(
    measurer: &dyn TextMeasurer,
    node: &LayoutBox<'_, '_>,
    line_inset: f32,
) -> InlineContributions {
    match node.node.node {
        Node::Text { text, .. } => inline_intrinsic_contributions(
            measurer,
            collect_text(node, text),
            node.style.white_space(),
            line_inset,
        ),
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

            if crate::table::grid_for_wrapper(node).is_some() {
                let [min, max] = super::refine::table::intrinsic_table_widths(
                    measurer,
                    node,
                    AvailableSize::Indefinite,
                );
                return InlineContributions::new(min, max);
            }

            if let Some(grid) = &node.grid {
                let items: Vec<_> = grid
                    .items
                    .iter()
                    .map(|item| {
                        let child = &node.children[item.source_index];
                        let span = grid.columns.indices(&item.columns);
                        let takes_minimum =
                            takes_content_minimum(&grid.columns, span.clone(), None);
                        let (contribution, _) =
                            grid_inline_contribution(measurer, child, takes_minimum);
                        TrackItem { span, contribution }
                    })
                    .collect();
                let min = grid.columns.intrinsic_size(&items, SizingSpace::MinContent);
                let max = grid.columns.intrinsic_size(&items, SizingSpace::MaxContent);
                return InlineContributions::new(min, css_px_max(min, max));
            }

            if node.display_behavior() == DisplayBoxBehavior::FlexContainer {
                return flex_inline_contributions(measurer, node);
            }

            let inline = InlineFormattingContext::collect(node).map_or(
                InlineContributions::ZERO,
                |context| {
                    let widths = inline_intrinsic_contributions(
                        measurer,
                        context.items,
                        context.owner.style.white_space(),
                        line_inset,
                    );
                    if widths == InlineContributions::ZERO {
                        return widths;
                    }
                    let with_insets =
                        |width: CssPx| CssPx::saturating(width.get() + 2.0 * line_inset);
                    InlineContributions::new(
                        with_insets(widths.min_content),
                        with_insets(widths.max_content),
                    )
                },
            );

            let block_children = node
                .children
                .iter()
                .filter(|child| {
                    child.flow_participation().contributes_to_parent_flow()
                        && !participates_in_parent_inline_flow(child)
                })
                .fold(InlineContributions::ZERO, |acc, child| {
                    acc.max_with(outer_intrinsic_contribution(measurer, child, line_inset))
                });

            inline.max_with(block_children)
        }
    }
}

/// Grid track contributions are outer sizes in the item's intrinsic
/// constraint space. Area-dependent item widths resolve in final layout.
pub(super) fn grid_inline_contribution(
    measurer: &dyn TextMeasurer,
    child: &LayoutBox<'_, '_>,
    takes_content_minimum: bool,
) -> (Contribution, IntrinsicSizes) {
    let (intrinsic, _) = intrinsic_sizes_for_layout_box(measurer, child);
    let style = super::refine::style_size_inputs_for_layout_box(child, AvailableSize::Indefinite);
    let axis = style.inline();
    let bounds = axis_constraints(axis, AvailableSize::Indefinite);
    let margins = child.flow_margins();
    let edges = if child.is_image() {
        style.box_metrics().image_inline_edges()
    } else {
        f64::from(style.box_metrics().inline_edges().get())
    } + f64::from(margins.inline_start().get())
        + f64::from(margins.inline_end().get());
    let outer = |content| (f64::from(bounds.clamp(content).get()) + edges).max(0.0);
    let preferred = match axis.preferred() {
        StylePreferredSize::Length(size) => Some(size),
        _ => None,
    };
    let min_content = intrinsic.min_content_inline_size();
    let max_content = intrinsic.max_content_inline_size();
    let (min_content, max_content) = if crate::table::grid_for_wrapper(child).is_some() {
        // Table intrinsic sizing already incorporates the grid's constraints.
        // Cell minima can expand a table beyond its preferred CSS width.
        let min = css_px_max(
            min_content,
            preferred.map_or(CssPx::ZERO, |size| bounds.clamp(size)),
        );
        (
            f64::from(min.get()) + edges,
            f64::from(css_px_max(min, max_content).get()) + edges,
        )
    } else {
        (
            outer(preferred.unwrap_or(min_content)),
            outer(preferred.unwrap_or(max_content)),
        )
    };
    let minimum = if preferred.is_some()
        || (takes_content_minimum
            && axis.min() == StyleMinimumSize::Auto
            && !child.overflow_policy.inline().creates_scroll_container())
    {
        min_content
    } else {
        outer(CssPx::ZERO)
    };
    (
        Contribution {
            minimum,
            min_content,
            max_content,
        },
        intrinsic,
    )
}

/// Inline intrinsic contributions in the supported flex subset. A wrapping
/// row can put its widest item on a line of its own for min-content sizing.
fn flex_inline_contributions(
    measurer: &dyn TextMeasurer,
    node: &LayoutBox<'_, '_>,
) -> InlineContributions {
    let context = FlexFormattingContext::collect(node);
    let row = context.is_row();
    let gutters = if row {
        gutters(resolve_gap(context.item_gap, None), context.items.len())
    } else {
        0.0
    };
    let mut min: f64 = if context.wraps() { 0.0 } else { gutters };
    let mut max: f64 = gutters;
    for input in &context.items {
        let item = &node.children[input.source_index];
        let [min_border, max_border] =
            flex_item_intrinsic_border_widths(measurer, item, row.then_some(input));
        let margins = item.flow_margins();
        let outer_edges =
            f64::from(margins.inline_start().get()) + f64::from(margins.inline_end().get());
        let min_outer = f64::from(min_border.get()) + outer_edges;
        let max_outer = f64::from(max_border.get()) + outer_edges;
        min = if row && !context.wraps() {
            min + min_outer
        } else {
            min.max(min_outer)
        };
        max = if row {
            max + max_outer
        } else {
            max.max(max_outer)
        };
    }
    InlineContributions::new(
        CssPx::saturating(min as f32),
        CssPx::saturating(max.max(min) as f32),
    )
}

fn flex_item_intrinsic_border_widths(
    measurer: &dyn TextMeasurer,
    item: &LayoutBox<'_, '_>,
    row_item: Option<&FlexItem>,
) -> [CssPx; 2] {
    let style = super::refine::style_size_inputs_for_layout_box(item, AvailableSize::Indefinite);
    let axis = style.inline();
    let preferred = match axis.preferred() {
        StylePreferredSize::Length(length) => Some(length),
        _ => None,
    };
    let bounds = axis_constraints(axis, AvailableSize::Indefinite);
    let (contributions, edges) = if item.is_image() {
        let image = flex_image_basis(
            item,
            image_space(None, None),
            SizeAxis::Inline,
            row_item.is_none(),
            None,
        );
        let width = image.inline.content().preferred_value();
        (
            InlineContributions::from_unbreakable(width),
            style.box_metrics().image_inline_edges(),
        )
    } else {
        (
            intrinsic_contributions_for_layout_box(measurer, item, 0.0),
            f64::from(style.box_metrics().inline_edges().get()),
        )
    };
    [contributions.min_content, contributions.max_content].map(|content| {
        let mut size = preferred.map_or(content.get(), |preferred| {
            if row_item.is_some() {
                preferred.get().max(content.get())
            } else {
                preferred.get()
            }
        });
        if let Some(item) = row_item {
            let base = length_basis(&item.basis, None).unwrap_or_else(|| match item.basis {
                FlexBasis::Auto => preferred.unwrap_or(contributions.max_content),
                FlexBasis::Intrinsic(IntrinsicSizeKeyword::MinContent) => contributions.min_content,
                _ => contributions.max_content,
            });
            if item.grow == 0.0 {
                size = size.min(base.get());
            }
            if item.shrink == 0.0 {
                size = size.max(base.get());
            }
        }
        let mut size = bounds.clamp(CssPx::saturating(size));
        if crate::table::grid_for_wrapper(item).is_some() {
            size = css_px_max(size, contributions.min_content);
        }
        CssPx::saturating((f64::from(size.get()) + edges) as f32)
    })
}

fn inline_intrinsic_contributions(
    measurer: &dyn TextMeasurer,
    items: Vec<InlineItem<'_, '_>>,
    owner_mode: WhiteSpace,
    line_inset: f32,
) -> InlineContributions {
    let mut kinds = Vec::new();
    let mut advances = Vec::new();
    let mut span_text = String::new();
    for prepared in prepare(items, owner_mode) {
        let item = prepared.item;
        let source = item.source;
        let style = source.style;
        let (kind, advance) = match item.kind {
            InlineItemKind::Text {
                text, preserved, ..
            } => {
                let mode = PreservedSpace::from_white_space(style.white_space());
                let measure = |text: &str| {
                    let text = visible_text(text);
                    if text.is_empty() {
                        0.0
                    } else {
                        non_negative_run_measure(measurer, TextRun { text: &text, style })
                    }
                };
                let width = measure(&text);
                let max = if !prepared.ends_span || !span_text.is_empty() {
                    span_text.push_str(&text);
                    if prepared.ends_span {
                        let width = measure(&span_text);
                        span_text.clear();
                        width
                    } else {
                        0.0
                    }
                } else {
                    width
                };
                let mut start = 0;
                let mut before = prepared.before;
                for at in prepared
                    .emergency
                    .iter()
                    .filter(|at| at.kind == SoftBreak::Anywhere)
                {
                    let end = at.byte;
                    if end > start {
                        kinds.push(RunItem::Word(before));
                        advances.push(IntrinsicAdvance::Text {
                            min: measure(&text[start..end]),
                            max: 0.0,
                            hangs: false,
                        });
                    }
                    before = Some(at.kind);
                    start = end;
                }
                (
                    if preserved {
                        RunItem::Preserved(mode, prepared.preserved_wraps_after)
                    } else {
                        RunItem::Word(before)
                    },
                    IntrinsicAdvance::Text {
                        min: if start == 0 {
                            width
                        } else {
                            measure(&text[start..])
                        },
                        max,
                        hangs: preserved && mode == PreservedSpace::PreWrap,
                    },
                )
            }
            InlineItemKind::Space { wraps, .. } => (
                RunItem::Space { wraps },
                IntrinsicAdvance::Collapsible(non_negative_run_measure(
                    measurer,
                    TextRun { text: " ", style },
                )),
            ),
            InlineItemKind::AtomicInline | InlineItemKind::Replaced(_) => {
                let contribution = outer_intrinsic_contribution(measurer, source, line_inset);
                (
                    RunItem::Atomic,
                    IntrinsicAdvance::Atomic {
                        min: contribution.min_content.get(),
                        max: contribution.max_content.get(),
                    },
                )
            }
            InlineItemKind::ForcedBreak(_) => (RunItem::ForcedBreak, IntrinsicAdvance::Break),
            InlineItemKind::BoxStart => (
                RunItem::Start(allows_wrap(style.white_space())),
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

    let runs = document_runs(&kinds, owner_mode);
    let mut min_content = 0.0f32;
    let mut max_content = 0.0f32;
    let mut line_start = 0;
    for (index, run) in runs.iter().enumerate() {
        let end = runs
            .get(index + 1)
            .map_or(advances.len(), |next| next.split);
        let extent = advances[run.split..end].iter().enumerate().fold(
            FittingAdvance::new(Progress::default()),
            |extent, (offset, advance)| {
                let in_content = run.content.contains(&(run.split + offset));
                match *advance {
                    IntrinsicAdvance::Edge(edge) => extent.edge(edge),
                    IntrinsicAdvance::Text { min, hangs, .. } => extent.text(min, hangs),
                    IntrinsicAdvance::Atomic { min, .. } => extent.text(min, false),
                    IntrinsicAdvance::Collapsible(width) if in_content => extent.text(width, false),
                    _ => extent,
                }
            },
        );
        min_content = min_content.max(extent.fitting.px());
        if run.forced || index + 1 == runs.len() {
            let width =
                advances[line_start..end]
                    .iter()
                    .fold(Progress::default(), |total, advance| match *advance {
                        IntrinsicAdvance::Edge(edge) => {
                            edge.widths().into_iter().fold(total, Progress::plus)
                        }
                        IntrinsicAdvance::Text { max, .. } => total.plus(max),
                        IntrinsicAdvance::Collapsible(width) => total.plus(width),
                        IntrinsicAdvance::Atomic { max, .. } => total.plus(max),
                        IntrinsicAdvance::Break => total,
                    });
            max_content = max_content.max(width.px());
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
    Text { min: f32, max: f32, hangs: bool },
    Collapsible(f32),
    Atomic { min: f32, max: f32 },
    Break,
}

fn outer_intrinsic_contribution(
    measurer: &dyn TextMeasurer,
    node: &LayoutBox<'_, '_>,
    line_inset: f32,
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

    let content = intrinsic_contributions_for_layout_box(measurer, node, line_inset);
    if let Some(grid) = crate::table::grid_for_wrapper(node) {
        let edges =
            super::refine::style_size_inputs_for_layout_box(grid, AvailableSize::Indefinite)
                .box_metrics()
                .image_inline_edges()
                + f64::from(margins.positive_inline_sum().get());
        let outer = |width: CssPx| CssPx::saturating((f64::from(width.get()) + edges) as f32);
        return InlineContributions::new(outer(content.min_content), outer(content.max_content));
    }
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
        ReplacedKind::Select => super::replaced::select_intrinsic_width(measurer, node.style),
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
        ReplacedKind::Select | ReplacedKind::Button => {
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

pub(super) fn css_px_max(a: CssPx, b: CssPx) -> CssPx {
    if a >= b { a } else { b }
}
