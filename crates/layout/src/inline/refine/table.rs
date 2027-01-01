use std::sync::Arc;

use css::{
    Length, LengthPercentage,
    values::{CaptionSide, TableLayout as Algorithm, VerticalAlign},
};

use super::{
    BoxSizing, FlowContentBox, ForcedAxisSizes, finish_resolved_size, flow_content_box, layout_box,
    normal_flow_child_inline_input, style_size_inputs_for_layout_box,
};
use crate::{
    AvailableSize, ConstraintSpace, CssPx, LayoutBox, ResolvedAxisSize, SignedCssPx,
    SizeResolutionInput, SizeResolutionReason, StylePreferredSize, TextMeasurer, UsedAxisSize,
    float::coordinate,
    inline::intrinsic::{css_px_max, intrinsic_table_part_widths},
    sizing::{StyleSizeInputs, axis_constraints},
    table::{
        ColumnWidth, Slots, TableLayout, TrackGeometry, algorithm, caption_side, spacing,
        split_wrapper,
    },
};

pub(in crate::inline) fn intrinsic_table_widths(
    measurer: &dyn TextMeasurer,
    wrapper: &LayoutBox<'_, '_>,
    basis: AvailableSize,
) -> [CssPx; 2] {
    let (grid, captions) = split_wrapper(&wrapper.children);
    let inputs = InlineInputs::new(grid, basis, None);
    let slots = Slots::collect(grid);
    let columns = inputs.columns(measurer, grid, &slots);
    let caption_min = caption_minimum(measurer, captions, inputs.algorithm);
    let [minimum, preferred] = inputs.natural_widths(&columns, caption_min);
    // The intrinsic sizes belong to the grid content box. The calling
    // formatting context adds grid edges when it sizes the table item.
    let minimum = inputs.constrained_width(minimum).max(minimum);
    [px(minimum), px(inputs.used_width(minimum, preferred))]
}

pub(super) fn layout_table(
    measurer: &dyn TextMeasurer,
    wrapper: &mut LayoutBox<'_, '_>,
    space: ConstraintSpace,
    sizing: BoxSizing,
) -> f32 {
    let [x, y] = [f64::from(wrapper.rect.x), f64::from(wrapper.rect.y)];
    let (forced_inline, forced_block) = match sizing {
        BoxSizing::Flow(sizes) => (sizes.inline, sizes.block),
        BoxSizing::Absolute(sizing) => (
            None,
            sizing.fill_block.then(|| {
                let style = style_size_inputs_for_layout_box(
                    wrapper,
                    space.containing_size().inline_size(),
                );
                crate::sizing::resolve_absolute_fill_block_size(SizeResolutionInput::new(
                    space,
                    style,
                    crate::IntrinsicSizes::zero(),
                ))
            }),
        ),
    };
    let (grid, captions) = wrapper
        .children
        .split_last_mut()
        .expect("a table wrapper has a grid");
    let inputs = InlineInputs::new(grid, space.containing_size().inline_size(), forced_inline);
    let slots = Slots::collect(grid);
    let mut columns = inputs.columns(measurer, grid, &slots);
    let caption_min = caption_minimum(measurer, captions, inputs.algorithm);
    let [min, max] = inputs.natural_widths(&columns, caption_min);
    let available = space
        .available_space()
        .inline_size()
        .definite_value()
        .map_or(max, |width| f64::from(width.get()) - inputs.edges);
    let width = inputs.used_width(min, available.min(max));
    let space_for_columns = width - gutters(columns.len(), inputs.gap);
    distribute_columns(&mut columns, space_for_columns);

    let grid_inline = axis_size(width, inputs.edges);
    let wrapper_width = grid_inline.border();
    let caption_heights = layout_captions(measurer, captions, x, wrapper_width);
    let grid_style = style_size_inputs_for_layout_box(grid, space.containing_size().inline_size());
    let edges = grid_style.box_metrics().image_block_edges();
    let block_min = preferred(
        grid_style.block().preferred(),
        space.containing_size().block_size(),
    )
    .unwrap_or(0.0);
    let block_min = forced_block.map_or(block_min, |size| {
        block_min
            .max(f64::from(size.border().get()) - edges - caption_heights.into_iter().sum::<f64>())
    });
    let grid_top = y + caption_heights[0];
    grid.rect.x = coordinate(x);
    grid.rect.y = coordinate(grid_top);
    grid.rect.width = wrapper_width.get();

    let content = flow_content_box(grid, grid_inline.content());
    let column_geometry = TrackGeometry::new(columns.iter().map(|column| column.used), inputs.gap);
    let row_gap = spacing(grid)[1];
    let (rows, baselines) =
        measure_rows(measurer, grid, &slots, &column_geometry, row_gap, block_min);
    let row_geometry = TrackGeometry::new(rows.iter().copied(), row_gap);
    place_grid_parts(
        grid,
        &slots,
        &column_geometry,
        &row_geometry,
        &baselines,
        content,
    );
    let grid_height = finish_resolved_size(
        grid,
        grid_inline,
        axis_size(row_geometry.extent().max(block_min), edges),
    );
    let bottom_top = caption_heights[0] + f64::from(grid_height);
    for caption in captions {
        let start = if caption_side(caption) == CaptionSide::Bottom {
            y + bottom_top
        } else {
            y
        };
        caption.shift_flow_subtree([0.0, coordinate(start)]);
    }

    wrapper.table_layout = Some(Arc::new(TableLayout {
        algorithm: inputs.algorithm,
        spacing: [inputs.gap, row_gap],
        slots,
        columns,
        rows,
    }));
    wrapper.rect.width = wrapper_width.get();
    finish_resolved_size(
        wrapper,
        axis_size(f64::from(wrapper_width.get()), 0.0),
        axis_size(bottom_top + caption_heights[1], 0.0),
    )
}

struct InlineInputs {
    algorithm: Algorithm,
    style: StyleSizeInputs,
    basis: AvailableSize,
    requested: Option<f64>,
    forced: Option<f64>,
    edges: f64,
    gap: f64,
}

impl InlineInputs {
    fn new(
        grid: &LayoutBox<'_, '_>,
        basis: AvailableSize,
        forced: Option<ResolvedAxisSize>,
    ) -> Self {
        let style = style_size_inputs_for_layout_box(grid, basis);
        let edges = style.box_metrics().image_inline_edges();
        let requested = preferred(style.inline().preferred(), basis);
        let forced = forced.map(|size| f64::from(size.content().value().get()));
        Self {
            algorithm: algorithm(grid, requested.is_some()),
            style,
            basis,
            requested,
            forced,
            edges,
            gap: spacing(grid)[0],
        }
    }

    fn constrained_width(&self, width: f64) -> f64 {
        f64::from(
            axis_constraints(self.style.inline(), self.basis)
                .clamp(px(width))
                .get(),
        )
    }

    fn used_width(&self, minimum: f64, available_content: f64) -> f64 {
        self.forced
            .unwrap_or_else(|| self.constrained_width(self.requested.unwrap_or(available_content)))
            .max(minimum)
    }

    fn natural_widths(&self, columns: &[ColumnWidth], caption_min: f64) -> [f64; 2] {
        let spacing = gutters(columns.len(), self.gap);
        let min = columns.iter().map(|track| track.min).sum::<f64>() + spacing;
        let max = columns.iter().map(|track| track.preferred).sum::<f64>() + spacing;
        let caption_min = caption_min - self.edges;
        [min.max(caption_min), max.max(caption_min)]
    }

    fn columns(
        &self,
        measurer: &dyn TextMeasurer,
        grid: &LayoutBox<'_, '_>,
        slots: &Slots,
    ) -> Vec<ColumnWidth> {
        let gap = self.gap;
        let basis = self.requested.map_or(AvailableSize::Indefinite, |width| {
            let width = self.forced.unwrap_or_else(|| self.constrained_width(width));
            AvailableSize::Definite(px(width - gutters(slots.hints.len(), gap)))
        });
        let hints = slots.hints.iter().map(|hint| resolve_hint(*hint, basis));
        if self.algorithm == Algorithm::Fixed {
            return fixed_columns(grid, slots, hints.collect(), basis, gap);
        }

        let mut columns: Vec<_> = hints
            .map(|hint| {
                let min = hint.unwrap_or(0.0);
                ColumnWidth {
                    min,
                    preferred: min,
                    used: 0.0,
                }
            })
            .collect();

        let mut spanning = Vec::new();
        for (slot, cell) in slots
            .cells(grid)
            .filter(|(slot, _)| !slot.columns.is_empty())
        {
            let widths = intrinsic_border_widths(measurer, cell, basis);
            if slot.columns.len() == 1 {
                let track = &mut columns[slot.columns.start];
                track.min = track.min.max(widths[0]);
                track.preferred = track.preferred.max(widths[1]);
            } else {
                spanning.push((slot.columns.clone(), widths));
            }
        }
        spanning.sort_by_key(|(span, _)| span.len());
        for (span, widths) in spanning {
            let tracks = &mut columns[span];
            let spacing = gap * (tracks.len() - 1) as f64;
            let share = |width: f64, existing: f64| {
                (width - spacing - existing).max(0.0) / tracks.len() as f64
            };
            let min_extra = share(widths[0], tracks.iter().map(|track| track.min).sum());
            let preferred_extra =
                share(widths[1], tracks.iter().map(|track| track.preferred).sum());
            for track in tracks {
                track.min += min_extra;
                track.preferred = (track.preferred + preferred_extra).max(track.min);
            }
        }
        columns
    }
}

fn fixed_columns(
    grid: &LayoutBox<'_, '_>,
    slots: &Slots,
    mut hints: Vec<Option<f64>>,
    basis: AvailableSize,
    gap: f64,
) -> Vec<ColumnWidth> {
    if let Some(first_row) = slots.rows.first() {
        let row = first_row.part.get(grid);
        for slot in first_row
            .cells
            .iter()
            .filter(|slot| !slot.columns.is_empty())
        {
            let child = &row.children[slot.child];
            let style = style_size_inputs_for_layout_box(child, basis);
            let Some(width) = preferred(style.inline().preferred(), basis) else {
                continue;
            };
            let width = f64::from(
                axis_constraints(style.inline(), basis)
                    .clamp(px(width))
                    .get(),
            );
            let tracks = &mut hints[slot.columns.clone()];
            let missing = tracks.iter().filter(|hint| hint.is_none()).count();
            if missing != 0 {
                let known = tracks.iter().flatten().sum::<f64>() + gap * (tracks.len() - 1) as f64;
                let share = (width + style.box_metrics().image_inline_edges() - known).max(0.0)
                    / missing as f64;
                for track in tracks {
                    track.get_or_insert(share);
                }
            }
        }
    }

    // Unspecified columns get first claim on the remaining width.
    let target = basis
        .definite_value()
        .map_or(0.0, |width| f64::from(width.get()));
    let missing = hints.iter().filter(|hint| hint.is_none()).count();
    let share = if missing == 0 {
        0.0
    } else {
        (target - hints.iter().flatten().sum::<f64>()).max(0.0) / missing as f64
    };
    hints
        .into_iter()
        .map(|hint| ColumnWidth {
            min: hint.unwrap_or(0.0),
            preferred: hint.unwrap_or(share),
            used: 0.0,
        })
        .collect()
}

fn distribute_columns(columns: &mut [ColumnWidth], target: f64) {
    if columns.is_empty() {
        return;
    }
    let minimum = columns.iter().map(|column| column.min).sum::<f64>();
    let preferred = columns.iter().map(|column| column.preferred).sum::<f64>();
    let beyond_preferred = (target - preferred).max(0.0) / columns.len() as f64;
    let progress = if preferred > minimum {
        ((target - minimum) / (preferred - minimum)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    for column in columns {
        column.used = column.min + (column.preferred - column.min) * progress + beyond_preferred;
    }
}

fn intrinsic_border_widths(
    measurer: &dyn TextMeasurer,
    box_: &LayoutBox<'_, '_>,
    basis: AvailableSize,
) -> [f64; 2] {
    let style = style_size_inputs_for_layout_box(box_, basis);
    let [min, max] = intrinsic_table_part_widths(measurer, box_);
    let bounds = axis_constraints(style.inline(), basis);
    let hint = preferred(style.inline().preferred(), basis).map_or(CssPx::ZERO, px);
    let min = css_px_max(min, bounds.clamp(css_px_max(min, hint)));
    let max = css_px_max(min, bounds.clamp(css_px_max(max, hint)));
    let edges = style.box_metrics().image_inline_edges();
    [min, max].map(|width| f64::from(width.get()) + edges)
}

fn caption_minimum(
    measurer: &dyn TextMeasurer,
    captions: &[LayoutBox<'_, '_>],
    algorithm: Algorithm,
) -> f64 {
    if algorithm == Algorithm::Fixed {
        return 0.0;
    }
    captions
        .iter()
        .map(|caption| {
            let margins = caption.flow_margins();
            intrinsic_border_widths(measurer, caption, AvailableSize::Indefinite)[0]
                + f64::from(margins.left().get())
                + f64::from(margins.right().get())
        })
        .fold(0.0, f64::max)
}

fn layout_captions(
    measurer: &dyn TextMeasurer,
    captions: &mut [LayoutBox<'_, '_>],
    x: f64,
    width: CssPx,
) -> [f64; 2] {
    let mut heights = [0.0; 2];
    let content = FlowContentBox {
        inline_start: SignedCssPx::saturating(coordinate(x)),
        inline_size: width,
        block_start: SignedCssPx::ZERO,
    };
    for caption in captions {
        let index = usize::from(caption_side(caption) == CaptionSide::Bottom);
        let margins = caption.flow_margins();
        let y = heights[index] + f64::from(margins.top().get());
        let inline = normal_flow_child_inline_input(content, caption, AvailableSize::Indefinite);
        let height = layout_box(
            measurer,
            caption,
            inline.border_x,
            coordinate(y),
            inline.constraints,
            BoxSizing::normal(),
            None,
        );
        heights[index] = y + f64::from(height) + f64::from(margins.bottom().get());
    }
    heights
}

fn measure_rows(
    measurer: &dyn TextMeasurer,
    grid: &mut LayoutBox<'_, '_>,
    slots: &Slots,
    columns: &TrackGeometry,
    gap: f64,
    minimum: f64,
) -> (Vec<f64>, Vec<f64>) {
    let mut heights = vec![0.0; slots.rows.len()];
    let mut baselines = vec![0.0_f64; slots.rows.len()];
    for (index, row) in slots.rows.iter().enumerate() {
        let layout = row.part.get_mut(grid);
        if !layout.is_anonymous() {
            heights[index] = length_hint(layout.style.height());
        }
        for slot in &row.cells {
            let cell = &mut layout.children[slot.child];
            let (_, width) = columns.area(slot.columns.clone());
            let basis = AvailableSize::Definite(px(width));
            let style = style_size_inputs_for_layout_box(cell, basis);
            let edges = style.box_metrics().image_inline_edges();
            let inline = axis_size(width - edges, edges);
            layout_box(
                measurer,
                cell,
                0.0,
                0.0,
                ConstraintSpace::new(cell.containing_block(), basis, AvailableSize::Indefinite),
                BoxSizing::Flow(ForcedAxisSizes {
                    inline: Some(inline),
                    measure_auto_block: true,
                    ..Default::default()
                }),
                None,
            );
            if cell_alignment(cell) == VerticalAlign::Baseline {
                baselines[index] = baselines[index].max(cell_baseline(cell));
            }
        }
        heights[index] = heights[index].max(baselines[index]);
    }
    let mut spanning = Vec::new();
    for (index, row) in slots.rows.iter().enumerate() {
        let layout = row.part.get(grid);
        for slot in &row.cells {
            let cell = &layout.children[slot.child];
            let size = cell_min_height(cell);
            let aligned = if cell_alignment(cell) == VerticalAlign::Baseline {
                size.max(
                    f64::from(cell.rect.height) + (baselines[index] - cell_baseline(cell)).max(0.0),
                )
            } else {
                size
            };
            if slot.row_end == index + 1 {
                heights[index] = heights[index].max(aligned);
            } else {
                spanning.push((index..slot.row_end, aligned));
            }
        }
    }
    spanning.sort_by_key(|(span, _)| span.len());
    for (span, height) in spanning {
        let tracks = &mut heights[span];
        let existing = tracks.iter().sum::<f64>() + gap * (tracks.len() - 1) as f64;
        let extra = (height - existing).max(0.0) / tracks.len() as f64;
        for track in tracks {
            *track += extra;
        }
    }

    if !heights.is_empty() {
        let extra = (minimum - gutters(heights.len(), gap) - heights.iter().sum::<f64>()).max(0.0)
            / heights.len() as f64;
        for height in &mut heights {
            *height += extra;
        }
    }
    (heights, baselines)
}

fn place_grid_parts(
    grid: &mut LayoutBox<'_, '_>,
    slots: &Slots,
    columns: &TrackGeometry,
    rows: &TrackGeometry,
    baselines: &[f64],
    content: FlowContentBox,
) {
    let origin = [
        f64::from(content.inline_start.get()),
        f64::from(content.block_start.get()),
    ];
    let (column_start, row_width) = columns.area(columns.tracks());
    let (row_start, columns_height) = rows.area(rows.tracks());
    for column in &slots.columns {
        let (x, width) = columns.area(column.columns.clone());
        set_part_rect(
            column.part.get_mut(grid),
            [origin[0] + x, origin[1] + row_start],
            width,
            columns_height,
        );
    }
    for group in &slots.row_groups {
        let (y, height) = rows.area(group.rows.clone());
        set_part_rect(
            &mut grid.children[group.child],
            [origin[0] + column_start, origin[1] + y],
            row_width,
            height,
        );
    }
    for (index, row) in slots.rows.iter().enumerate() {
        let (y, height) = rows.area(index..index + 1);
        let layout = row.part.get_mut(grid);
        let y = origin[1] + y;
        set_part_rect(layout, [origin[0] + column_start, y], row_width, height);
        for slot in &row.cells {
            let (x, _) = columns.area(slot.columns.clone());
            let (_, height) = rows.area(index..slot.row_end);
            let cell = &mut layout.children[slot.child];
            let offset = match cell_alignment(cell) {
                VerticalAlign::Top => 0.0,
                VerticalAlign::Bottom => (height - f64::from(cell.rect.height)).max(0.0),
                VerticalAlign::Baseline => (baselines[index] - cell_baseline(cell)).max(0.0),
            };
            cell.shift_flow_subtree([coordinate(origin[0] + x), coordinate(y)]);
            let offset = px(offset).get();
            if offset != 0.0 {
                for child in &mut cell.children {
                    child.shift_flow_subtree([0.0, offset]);
                }
            }
            cell.table_cell_inset = offset;
            let size = cell.used_content_size.expect("the cell was measured");
            let edges = cell.box_metrics();
            let block_edges = [
                edges.border_top,
                edges.padding_top,
                edges.padding_bottom,
                edges.border_bottom,
            ]
            .into_iter()
            .map(f64::from)
            .sum::<f64>();
            finish_resolved_size(
                cell,
                ResolvedAxisSize::new(size.inline(), px(f64::from(cell.rect.width))),
                axis_size(height - block_edges, block_edges),
            );
        }
    }
}

fn cell_alignment(cell: &LayoutBox<'_, '_>) -> VerticalAlign {
    if cell.is_anonymous() {
        VerticalAlign::Baseline
    } else {
        cell.style.vertical_align()
    }
}

fn cell_baseline(cell: &LayoutBox<'_, '_>) -> f64 {
    cell.first_flow_baseline.map_or_else(
        || f64::from(cell.content_y()) + f64::from(cell.content_height()),
        f64::from,
    )
}

fn cell_min_height(cell: &LayoutBox<'_, '_>) -> f64 {
    let edges = style_size_inputs_for_layout_box(cell, AvailableSize::Indefinite).box_metrics();
    let height = if cell.is_anonymous() {
        0.0
    } else {
        length_hint(cell.style.height())
    };
    f64::from(cell.rect.height).max(height + edges.image_block_edges())
}

fn set_part_rect(part: &mut LayoutBox<'_, '_>, [x, y]: [f64; 2], width: f64, height: f64) {
    part.rect.x = coordinate(x);
    part.rect.y = coordinate(y);
    let inline = axis_size(width, 0.0);
    part.rect.width = inline.border().get();
    finish_resolved_size(part, inline, axis_size(height, 0.0));
}

fn length_hint(value: Option<LengthPercentage>) -> f64 {
    resolve_hint(value, AvailableSize::Indefinite).unwrap_or(0.0)
}

fn resolve_hint(value: Option<LengthPercentage>, basis: AvailableSize) -> Option<f64> {
    match value? {
        LengthPercentage::Length(Length::Px(value)) => Some(f64::from(value)),
        LengthPercentage::Percentage(value) => basis
            .definite_value()
            .map(|basis| f64::from(basis.get()) * f64::from(value.fraction())),
    }
}

fn preferred(value: StylePreferredSize, basis: AvailableSize) -> Option<f64> {
    match value {
        StylePreferredSize::Auto => None,
        StylePreferredSize::Length(length) => Some(f64::from(length.get())),
        StylePreferredSize::Percentage(percentage) => percentage
            .resolve_against(basis)
            .map(|px| f64::from(px.get())),
    }
}

fn gutters(count: usize, gap: f64) -> f64 {
    if count == 0 {
        0.0
    } else {
        (count + 1) as f64 * gap
    }
}

fn px(value: f64) -> CssPx {
    CssPx::saturating(value as f32)
}

fn axis_size(content: f64, edges: f64) -> ResolvedAxisSize {
    let content = px(content);
    ResolvedAxisSize::new(
        UsedAxisSize::unconstrained(content, SizeResolutionReason::AutoContentBased),
        px(f64::from(content.get()) + edges),
    )
}
