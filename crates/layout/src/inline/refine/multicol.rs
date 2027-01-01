use std::sync::Arc;

use css::BreakBetween;

use super::{
    FlowContentBox, layout_block_children, layout_inline_content, prelayout_inline_blocks,
    size_replaced_inline_children,
};
use crate::{
    AvailableSize, FlowParticipation, LayoutBox, ResolvedAxisSize, TextMeasurer,
    float::{FloatContext, coordinate},
    fragmentation::break_controls,
    inline::engine::column_measurement_lines,
    multicol::{self, ColumnFlow, ColumnLayout, ColumnRequest, FlowUnit},
};

/// A float in the shared block flow needs exclusions that restart at each
/// column. Independent descendant formatting contexts keep their own floats.
pub(super) fn has_shared_floats(node: &LayoutBox<'_, '_>) -> bool {
    node.children
        .iter()
        .any(|child| match child.flow_participation() {
            FlowParticipation::Float(_) => true,
            flow => {
                flow.contributes_to_parent_flow()
                    && !child.establishes_float_context()
                    && !child.is_line_placed_atomic()
                    && has_shared_floats(child)
            }
        })
}

pub(super) fn layout_columns(
    measurer: &dyn TextMeasurer,
    node: &mut LayoutBox<'_, '_>,
    content: FlowContentBox,
    percentage_block_basis: AvailableSize,
    resolve_block_size: impl FnOnce(f32) -> ResolvedAxisSize,
) -> ResolvedAxisSize {
    let request =
        ColumnRequest::from_style(node.style).expect("a multicol has computed column inputs");
    let geometry = request.resolve(node.style, content.inline_size);
    let column = FlowContentBox {
        inline_size: geometry.width,
        ..content
    };
    let fill = multicol::fill(node.style);
    let mut floats = FloatContext::default();
    let (flow, mut units, flow_end) = if node.establishes_inline_formatting_context() {
        let x = column.inline_start.get();
        let y = column.block_start.get();
        let width = column.inline_size.get();
        size_replaced_inline_children(measurer, node, x, y, width);
        prelayout_inline_blocks(measurer, node, column, false);
        let lines = column_measurement_lines(measurer, node, width);
        let baseline = lines.first().map(|line| {
            coordinate(f64::from(y) - f64::from(node.rect.y) + f64::from(line.baseline))
        });
        let units: Vec<_> = lines
            .into_iter()
            .map(|line| {
                let top = f64::from(line.rect.y);
                FlowUnit {
                    top,
                    bottom: top + f64::from(line.rect.height),
                    forced_start_margin: None,
                }
            })
            .collect();
        node.first_flow_baseline = baseline;
        let flow_end = units.last().map_or(0.0, |unit| unit.bottom);
        layout_block_children(
            measurer,
            node,
            column,
            percentage_block_basis,
            coordinate(flow_end),
            &mut floats,
        );
        (ColumnFlow::Lines, units, flow_end)
    } else {
        // Keep small advances representable even when the document origin is large.
        let local = FlowContentBox {
            inline_start: crate::SignedCssPx::ZERO,
            block_start: crate::SignedCssPx::ZERO,
            ..column
        };
        layout_inline_content(measurer, node, local, &floats);
        let flow_end = layout_block_children(
            measurer,
            node,
            local,
            percentage_block_basis,
            0.0,
            &mut floats,
        );
        let (children, units) = block_units(node);
        (
            ColumnFlow::Blocks(children.into()),
            units,
            f64::from(flow_end),
        )
    };

    if let Some(last) = units.last_mut() {
        // Include the final adjoining margin in the same extent used for
        // both column admission and balancing.
        last.bottom = last.bottom.max(flow_end);
    }
    let preferred = multicol::preferred_height(&units, geometry.count, fill);
    let block_size = resolve_block_size(preferred);
    let height = block_size.content().value().get();
    let layout = ColumnLayout {
        geometry,
        height,
        fill,
        flow,
        columns: multicol::columns(&units, f64::from(preferred.min(height))).collect(),
    };
    if let ColumnFlow::Blocks(children) = &layout.flow {
        place_blocks(node, &layout, children, content);
    }
    node.column_layout = Some(Arc::new(layout));
    block_size
}

fn block_units(node: &LayoutBox<'_, '_>) -> (Vec<usize>, Vec<FlowUnit>) {
    let mut children = Vec::new();
    let mut units = Vec::new();
    let mut break_after = false;
    for (index, child) in node.children.iter().enumerate() {
        let Some(placement) = child.block_flow_placement() else {
            continue;
        };
        let controls = break_controls(child);
        let force =
            break_after || controls.is_some_and(|breaks| breaks.before == BreakBetween::Column);
        let top = f64::from(placement.border_block_start().get());
        units.push(FlowUnit {
            top,
            bottom: top + f64::from(child.rect.height),
            forced_start_margin: force
                .then(|| f64::from(child.block_margin_collapse.start.value().get())),
        });
        children.push(index);
        break_after = controls.is_some_and(|breaks| breaks.after == BreakBetween::Column);
    }
    (children, units)
}

fn place_blocks(
    node: &mut LayoutBox<'_, '_>,
    layout: &ColumnLayout,
    children: &[usize],
    content: FlowContentBox,
) {
    let origin = [content.inline_start.get(), content.block_start.get()];
    let mut placements = layout
        .columns
        .iter()
        .enumerate()
        .flat_map(|(index, column)| {
            let offset = [
                coordinate(f64::from(origin[0]) + layout.geometry.inline_offset(index)),
                coordinate(f64::from(origin[1]) - column.flow_origin),
            ];
            children[column.units.clone()]
                .iter()
                .copied()
                .map(move |child| (child, offset))
        })
        .peekable();

    let mut offset = origin;
    for (index, child) in node.children.iter_mut().enumerate() {
        if let Some((_, placement)) = placements.next_if(|(child, _)| *child == index) {
            offset = placement;
            child.shift_flow_subtree(offset);
        } else if child.positioning_scheme().is_absolutely_positioned() {
            // Keep the existing static anchor next to the preceding in-flow
            // child. Explicit insets still use the positioned containing block.
            child.shift_flow_subtree(offset);
        }
    }
}
