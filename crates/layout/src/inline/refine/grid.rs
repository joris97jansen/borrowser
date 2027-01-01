use std::sync::Arc;

use css::{
    ComputedStyle, PropertyId,
    values::{
        AlignmentPosition, ComputedAdvancedLayoutValue, ContentAlignment, ItemAlignment,
        OverflowAlignment,
    },
};

use super::{
    BoxSizing, FlowContentBox, ForcedAxisSizes, definite_normal_flow_block_size,
    finish_resolved_size, layout_box, normal_flow_sizing_mode, resolve_block_axis_size,
    style_size_inputs_for_layout_box,
};
use crate::{
    AvailableSize, AvailableSpace, ConstraintSpace, CssPx, IntrinsicSizes, LayoutBox,
    NormalFlowSizingMode, Rectangle, ResolvedAxisSize, SizeAxis, SizeResolutionInput,
    SizeResolutionReason, StyleMinimumSize, StylePreferredSize, TextMeasurer, UsedAxisSize,
    flex::lines::{baseline_fallback, positional_offset},
    float::coordinate,
    grid::{
        GridItemLayout, GridLayout, computed, item_source,
        sizing::{Contribution, SizingSpace, TrackItem, takes_content_minimum},
    },
    inline::intrinsic::grid_inline_contribution,
    sizing::axis_constraints,
};

pub(super) fn clear_measurements(node: &mut LayoutBox<'_, '_>) {
    node.grid_layout = None;
    for child in &mut node.children {
        clear_measurements(child);
    }
}

pub(super) fn layout_grid_container(
    measurer: &dyn TextMeasurer,
    node: &mut LayoutBox<'_, '_>,
    sizing_input: SizeResolutionInput,
    inline_size: ResolvedAxisSize,
    content_box: FlowContentBox,
    forced_block: Option<(ResolvedAxisSize, bool)>,
) -> f32 {
    let grid = Arc::clone(
        node.grid
            .as_ref()
            .expect("a Grid container has placement inputs"),
    );
    let previous = node.grid_layout.take();
    let mode = normal_flow_sizing_mode(node);
    let known_block = forced_block
        .or_else(|| definite_normal_flow_block_size(sizing_input, mode).map(|size| (size, true)));
    let row_basis =
        known_block.and_then(|(size, definite)| definite.then_some(size.content().value()));
    node.child_block_percentage_basis =
        row_basis.map_or(AvailableSize::Indefinite, AvailableSize::Definite);

    let width = f64::from(content_box.inline_size.get());
    let mut intrinsic = Vec::with_capacity(grid.items.len());
    let mut columns = Vec::with_capacity(grid.items.len());
    let mut alignments = Vec::with_capacity(grid.items.len());
    let defaults = [
        item_alignment(Some(node.style), PropertyId::JustifyItems),
        item_alignment(Some(node.style), PropertyId::AlignItems),
    ];
    for (index, item) in grid.items.iter().enumerate() {
        let child = &node.children[item.source_index];
        let span = grid.columns.indices(&item.columns);
        // The preliminary row measurement can lay out a nested Grid again.
        // Its inline intrinsic contributions are independent of area width.
        let (contribution, sizes) = previous.as_ref().map_or_else(
            || {
                let takes_minimum = takes_content_minimum(&grid.columns, span.clone(), Some(width));
                grid_inline_contribution(measurer, child, takes_minimum)
            },
            |layout| {
                let prior = &layout.items[index];
                (prior.contributions[0], prior.intrinsic)
            },
        );
        columns.push(TrackItem { span, contribution });
        intrinsic.push(sizes);
        let source = item_source(child);
        let style = (!source.is_anonymous()).then_some(source.style);
        let alignment = [PropertyId::JustifySelf, PropertyId::AlignSelf]
            .map(|property| item_alignment(style, property));
        alignments.push(std::array::from_fn(|axis| {
            let value = match alignment[axis] {
                ItemAlignment::Auto => defaults[axis],
                value => value,
            };
            effective_alignment(value, child.is_image())
        }));
    }
    let columns_layout = grid.columns.layout(
        &columns,
        SizingSpace::Definite(width),
        width,
        content_alignment(node.style, PropertyId::JustifyContent),
        true,
    );
    let origin = [
        content_box.inline_start.get(),
        content_box.block_start.get(),
    ];
    for child in &mut node.children {
        if child.positioning_scheme().is_absolutely_positioned() {
            child.absolute_position = Some(crate::absolute::AbsolutePosition::StaticAnchor(origin));
        }
    }

    let row_basis = row_basis.map(|size| f64::from(size.get()));
    let needs_row_measurement = grid.rows.has_intrinsic_tracks(row_basis);
    let mut rows = Vec::with_capacity(grid.items.len());
    let mut measured_heights = Vec::with_capacity(grid.items.len());
    for (index, item) in grid.items.iter().enumerate() {
        let span = grid.rows.indices(&item.rows);
        let child = &mut node.children[item.source_index];
        let (_, width) = columns_layout.area(columns[index].span.clone());
        let measured = needs_row_measurement.then(|| {
            if let Some([prior_width, height]) = previous
                .as_ref()
                .and_then(|layout| layout.items[index].measured)
                && prior_width == width
            {
                return height;
            }
            ItemSizing::new(child, width, None, intrinsic[index], alignments[index])
                .layout(measurer, child);
            f64::from(child.rect.height)
        });
        let takes_minimum = takes_content_minimum(&grid.rows, span.clone(), row_basis);
        let contribution = measured.map_or(Contribution::default(), |height| {
            block_contribution(child, width, height, takes_minimum)
        });
        rows.push(TrackItem { span, contribution });
        measured_heights.push(measured);
    }

    let natural_height = if known_block.is_none() {
        grid.rows
            .intrinsic_size(&rows, SizingSpace::MaxContent)
            .get()
    } else {
        0.0
    };
    let block_size = known_block.map_or_else(
        || resolve_block_axis_size(sizing_input, mode, natural_height),
        |(size, _)| size,
    );
    let height = f64::from(block_size.content().value().get());
    let row_space =
        if row_basis.is_some() || (known_block.is_none() && height > f64::from(natural_height)) {
            SizingSpace::Definite(height)
        } else {
            SizingSpace::MaxContent
        };
    let rows_layout = grid.rows.layout(
        &rows,
        row_space,
        height,
        content_alignment(node.style, PropertyId::AlignContent),
        false,
    );

    let mut items = Vec::with_capacity(grid.items.len());
    for (index, item) in grid.items.iter().enumerate() {
        let child = &mut node.children[item.source_index];
        let (x, width) = columns_layout.area(columns[index].span.clone());
        let (y, height) = rows_layout.area(rows[index].span.clone());
        let sizing = ItemSizing::new(
            child,
            width,
            Some(height),
            intrinsic[index],
            alignments[index],
        );
        sizing.layout(measurer, child);
        let inset = sizing.inset(child, [width, height], alignments[index]);
        child.shift_flow_subtree([
            coordinate(f64::from(origin[0]) + x + inset[0]),
            coordinate(f64::from(origin[1]) + y + inset[1]),
        ]);
        child.grid_area = Some(Rectangle {
            x: coordinate(x),
            y: coordinate(y),
            width: CssPx::saturating(width as f32).get(),
            height: CssPx::saturating(height as f32).get(),
        });
        items.push(GridItemLayout {
            intrinsic: intrinsic[index],
            contributions: [columns[index].contribution, rows[index].contribution],
            alignment: alignments[index],
            stretched: sizing.stretched,
            inset,
            measured: measured_heights[index].map(|height| [width, height]),
        });
    }
    node.grid_layout = Some(Arc::new(GridLayout {
        columns: columns_layout,
        rows: rows_layout,
        items,
    }));
    finish_resolved_size(node, inline_size, block_size)
}

fn item_space(child: &LayoutBox<'_, '_>, width: f64, height: Option<f64>) -> ConstraintSpace {
    let available = |size: f64| AvailableSize::Definite(CssPx::saturating(size as f32));
    let margins = child.flow_margins();
    ConstraintSpace::new(
        child.containing_block(),
        available(width),
        height.map_or(AvailableSize::Indefinite, available),
    )
    .with_available_space(AvailableSpace::new(
        available(
            width - f64::from(margins.inline_start().get()) - f64::from(margins.inline_end().get()),
        ),
        height.map_or(AvailableSize::Indefinite, |height| {
            available(
                height
                    - f64::from(margins.block_start().get())
                    - f64::from(margins.block_end().get()),
            )
        }),
    ))
}

fn block_contribution(
    child: &LayoutBox<'_, '_>,
    width: f64,
    measured: f64,
    takes_minimum: bool,
) -> Contribution {
    let space = item_space(child, width, None);
    let style = style_size_inputs_for_layout_box(child, space.containing_size().inline_size());
    let input = SizeResolutionInput::new(space, style, IntrinsicSizes::zero());
    let axis = input.style().block();
    let margins = child.flow_margins();
    let margin = f64::from(margins.block_start().get()) + f64::from(margins.block_end().get());
    let natural = (measured + margin).max(0.0);
    let minimum = if matches!(axis.preferred(), StylePreferredSize::Length(_))
        || (takes_minimum
            && axis.min() == StyleMinimumSize::Auto
            && !child.overflow_policy.block().creates_scroll_container())
    {
        natural
    } else {
        let minimum = axis_constraints(axis, AvailableSize::Indefinite).clamp(CssPx::ZERO);
        (f64::from(minimum.get()) + edges(child, input, SizeAxis::Block) + margin).max(0.0)
    };
    Contribution {
        minimum,
        min_content: natural,
        max_content: natural,
    }
}

struct ItemSizing {
    space: ConstraintSpace,
    forced: ForcedAxisSizes,
    stretched: [bool; 2],
}

impl ItemSizing {
    fn new(
        child: &LayoutBox<'_, '_>,
        width: f64,
        height: Option<f64>,
        intrinsic: IntrinsicSizes,
        alignment: [ItemAlignment; 2],
    ) -> Self {
        let space = item_space(child, width, height);
        let style = style_size_inputs_for_layout_box(child, space.containing_size().inline_size());
        let input = SizeResolutionInput::new(space, style, intrinsic);
        let stretched = [
            style.inline().preferred() == StylePreferredSize::Auto
                && alignment[0] == ItemAlignment::Stretch,
            height.is_some()
                && style.block().preferred() == StylePreferredSize::Auto
                && alignment[1] == ItemAlignment::Stretch,
        ];
        let mut image_range = crate::replaced::length::Range::default();
        let inline = if stretched[0] {
            Some(stretch(child, input, SizeAxis::Inline, &mut image_range))
        } else if child.is_image() {
            None
        } else {
            let mode = if style.inline().preferred() == StylePreferredSize::Auto {
                NormalFlowSizingMode::AtomicInline
            } else {
                normal_flow_sizing_mode(child)
            };
            Some(crate::resolve_normal_flow_inline_size(input, mode))
        };
        let forced = ForcedAxisSizes {
            inline,
            block: stretched[1].then(|| stretch(child, input, SizeAxis::Block, &mut image_range)),
            image_range,
            block_definite: stretched[1],
            grid_item: true,
            ..Default::default()
        };
        Self {
            space,
            forced,
            stretched,
        }
    }

    fn layout(&self, measurer: &dyn TextMeasurer, child: &mut LayoutBox<'_, '_>) {
        layout_box(
            measurer,
            child,
            0.0,
            0.0,
            self.space,
            BoxSizing::Flow(self.forced),
            None,
        );
    }

    fn inset(
        &self,
        child: &LayoutBox<'_, '_>,
        area: [f64; 2],
        alignment: [ItemAlignment; 2],
    ) -> [f64; 2] {
        let margins = child.flow_margins();
        let starts = [margins.inline_start(), margins.block_start()];
        let ends = [margins.inline_end(), margins.block_end()];
        let sizes = [child.rect.width, child.rect.height];
        std::array::from_fn(|axis| {
            let start = f64::from(starts[axis].get());
            let free = area[axis] - f64::from(sizes[axis]) - start - f64::from(ends[axis].get());
            start
                + match alignment[axis] {
                    ItemAlignment::Position(overflow, position) => {
                        positional_offset(position, overflow, free, false, axis == 0)
                    }
                    ItemAlignment::Baseline(baseline) => positional_offset(
                        baseline_fallback(baseline),
                        Some(OverflowAlignment::Safe),
                        free,
                        false,
                        axis == 0,
                    ),
                    _ => 0.0,
                }
        })
    }
}

fn edges(child: &LayoutBox<'_, '_>, input: SizeResolutionInput, axis: SizeAxis) -> f64 {
    let metrics = input.style().box_metrics();
    match (axis, child.is_image()) {
        (SizeAxis::Inline, false) => f64::from(metrics.inline_edges().get()),
        (SizeAxis::Block, false) => f64::from(metrics.block_edges().get()),
        (SizeAxis::Inline, true) => metrics.image_inline_edges(),
        (SizeAxis::Block, true) => metrics.image_block_edges(),
    }
}

fn stretch(
    child: &LayoutBox<'_, '_>,
    input: SizeResolutionInput,
    axis: SizeAxis,
    image_range: &mut crate::replaced::length::Range,
) -> ResolvedAxisSize {
    let space = input.constraint_space();
    let available = match axis {
        SizeAxis::Inline => space.available_inline_size(),
        SizeAxis::Block => space.available_block_size(),
    };
    let axis_style = input.style().axis(axis);
    let available = available
        .definite_value()
        .expect("Grid stretches into a resolved area");
    let edges = edges(child, input, axis);
    let offered = (f64::from(available.get()) - edges).max(0.0);
    let preferred = if child.is_image() {
        image_range.component(offered).unwrap_or(CssPx::ZERO)
    } else {
        CssPx::saturating(offered as f32)
    };
    let (value, applied) = axis_constraints(axis_style, space.containing_size_for_axis(axis))
        .clamp_with_applied_constraint(preferred);
    let used =
        UsedAxisSize::constrained(preferred, SizeResolutionReason::GridStretch, value, applied);
    ResolvedAxisSize::new(
        used,
        CssPx::saturating((f64::from(value.get()) + edges) as f32),
    )
}

fn content_alignment(style: &ComputedStyle, property: PropertyId) -> ContentAlignment {
    let ComputedAdvancedLayoutValue::ContentAlignment(value) = computed(Some(style), property)
    else {
        unreachable!("Grid content alignment is typed");
    };
    value
}

fn item_alignment(style: Option<&ComputedStyle>, property: PropertyId) -> ItemAlignment {
    let ComputedAdvancedLayoutValue::ItemAlignment(value) = computed(style, property) else {
        unreachable!("Grid item alignment is typed");
    };
    value
}

fn effective_alignment(value: ItemAlignment, replaced: bool) -> ItemAlignment {
    match value {
        ItemAlignment::Auto | ItemAlignment::Normal if replaced => {
            ItemAlignment::Position(None, AlignmentPosition::Start)
        }
        ItemAlignment::Auto | ItemAlignment::Normal => ItemAlignment::Stretch,
        value => value,
    }
}
