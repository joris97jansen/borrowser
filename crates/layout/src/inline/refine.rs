use css::{Clear, Display};
use html::Node;

use crate::flex::{input::FlexFormattingContext, resolve_flex_main_axis_layout_with_gap};
use crate::float::{Clearance, FloatArea, FloatContext, FloatFit, coordinate};
use crate::margin_collapse::{is_in_flow_block, prepare_block_margins};
use crate::replaced::length::Range as ImageRange;
use crate::replaced::size::image_flex_content;
use crate::{
    AvailableSize, AvailableSpace, BlockFlowMarginCollapseCursor, BlockFormattingParticipation,
    BoxKind, ConstraintSpace, CssPx, DisplayBoxBehavior, FlexFormattingParticipation,
    FlexItemCrossAxisInput, FlexItemCrossAxisLayout, FlexItemMainAxisInput, FlexItemMainAxisLayout,
    FloatSide, FlowParticipation, InitialContainingBlock, IntrinsicSizes, LayoutBox,
    NormalFlowSizingMode, Rectangle, ResolvedAxisSize, SignedCssPx, SizeResolutionInput,
    SizeResolutionReason, StylePreferredSize, StyleSizeInputs, TextMeasurer, UsedAxisSize,
    UsedContentSize, resolve_flex_cross_axis_layout, resolve_flex_distributed_block_size,
    resolve_flex_distributed_inline_size, resolve_normal_flow_block_size,
    resolve_normal_flow_inline_size,
};

use super::engine::measure_document_lines;
use super::intrinsic::intrinsic_sizes_for_layout_box;
use super::replaced::size_replaced_inline_children;
use super::tokens::collect_inline_tokens_for_block_layout;

#[derive(Clone, Copy, Debug, PartialEq)]
struct FlowContentBox {
    inline_start: SignedCssPx,
    inline_size: CssPx,
    block_start: SignedCssPx,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct NormalFlowChildInlineInput {
    border_x: f32,
    constraints: ConstraintSpace,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct ForcedAxisSizes {
    inline: Option<ResolvedAxisSize>,
    block: Option<ResolvedAxisSize>,
    image_range: ImageRange,
}

#[derive(Clone, Copy)]
enum BoxSizing {
    Flow(ForcedAxisSizes),
    Absolute(crate::absolute::AbsoluteSizing),
}

impl BoxSizing {
    fn normal() -> Self {
        Self::Flow(ForcedAxisSizes::default())
    }
}

pub(crate) fn layout_absolute_subtree(
    measurer: &dyn TextMeasurer,
    node: &mut LayoutBox<'_, '_>,
    sizing: crate::absolute::AbsoluteSizing,
) {
    prepare_block_margins(node);
    layout_box(
        measurer,
        node,
        0.0,
        0.0,
        sizing.space,
        BoxSizing::Absolute(sizing),
        None,
    );
}

pub fn refine_layout_with_inline<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    layout_root: &mut LayoutBox<'style_tree, 'dom>,
) {
    if !participates_in_parent_normal_flow(layout_root) {
        return;
    }
    let initial = InitialContainingBlock::new(layout_root.rect.width, None);
    refine_layout_with_containing_block(measurer, layout_root, initial);
}

pub(crate) fn refine_layout_with_containing_block(
    measurer: &dyn TextMeasurer,
    layout_root: &mut LayoutBox<'_, '_>,
    initial: InitialContainingBlock,
) {
    if !participates_in_parent_normal_flow(layout_root) {
        return;
    }

    let rect = layout_root.rect;
    let constraints = ConstraintSpace::new(
        None,
        AvailableSize::Definite(initial.width()),
        initial.height(),
    );

    prepare_block_margins(layout_root);
    layout_box(
        measurer,
        layout_root,
        rect.x,
        rect.y,
        constraints,
        BoxSizing::normal(),
        None,
    );
    crate::absolute::place_positioned_boxes(measurer, layout_root, initial);
}

fn layout_box<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    node: &mut LayoutBox<'style_tree, 'dom>,
    x: f32,
    y: f32,
    constraints: ConstraintSpace,
    sizing: BoxSizing,
    enclosing_floats: Option<&mut FloatContext>,
) -> f32 {
    // Position & width are authoritative here
    node.rect.x = x;
    node.rect.y = y;
    node.float_band = None;
    node.clearance = None;
    node.line_floats = None;

    if matches!(
        node.node.node,
        Node::Text { .. }
            | Node::Comment { .. }
            | Node::ProcessingInstruction { .. }
            | Node::DocumentType { .. }
    ) {
        node.rect.width = 0.0;
        node.rect.height = 0.0;
        node.used_content_size = None;
        return 0.0;
    }

    let forced_sizes = match sizing {
        BoxSizing::Flow(forced) => forced,
        BoxSizing::Absolute(_) => ForcedAxisSizes::default(),
    };

    if node.is_image() {
        let containing_width = constraints
            .containing_size()
            .inline_size()
            .definite_value()
            .map(CssPx::get);
        let mut image = crate::replaced::size::resolve_image(
            node.style,
            node.replaced_intrinsic.unwrap_or_default(),
            match sizing {
                BoxSizing::Flow(_) => {
                    crate::replaced::size::image_space(containing_width, containing_width)
                }
                BoxSizing::Absolute(_) => constraints,
            },
            node.kind == BoxKind::ReplacedInline,
            [forced_sizes.inline, forced_sizes.block],
        );
        image.range.include(forced_sizes.image_range);
        image.apply(node);
        return node.rect.height;
    }

    let mode = normal_flow_sizing_mode(node);
    let (sizing_input, _) = size_resolution_input_for_layout_box(measurer, node, constraints);
    let inline_mode = match sizing {
        BoxSizing::Absolute(sizing)
            if sizing.shrink_to_fit_inline
                && sizing_input.style().inline().preferred() == StylePreferredSize::Auto =>
        {
            NormalFlowSizingMode::AtomicInline
        }
        _ => mode,
    };
    let inline_size = forced_sizes
        .inline
        .unwrap_or_else(|| resolve_normal_flow_inline_size(sizing_input, inline_mode));
    let forced_block = match sizing {
        BoxSizing::Absolute(sizing) if sizing.fill_block => Some(
            crate::sizing::resolve_absolute_fill_block_size(sizing_input),
        ),
        _ => forced_sizes.block,
    };
    node.rect.width = inline_size.border().get();
    let content_box = flow_content_box(node, inline_size.content());

    let mut local_floats = FloatContext::default();
    let floats = enclosing_floats
        .filter(|_| !node.establishes_float_context())
        .unwrap_or(&mut local_floats);

    let inline_height = if let Node::Element { element } = node.node.node {
        // Preserve the legacy inline HTML root behavior.
        if !node.is_anonymous()
            && element.expanded_name().is_html("html")
            && node.style.display() == Display::Inline
            && matches!(sizing, BoxSizing::Flow(_))
        {
            size_replaced_inline_children(
                measurer,
                node,
                content_box.inline_start.get(),
                content_box.block_start.get(),
                content_box.inline_size.get(),
            );

            let block_size = forced_block.unwrap_or_else(zero_block_axis_size);
            return finish_resolved_size(node, inline_size, block_size);
        }

        if node.display_behavior() == DisplayBoxBehavior::FlexContainer {
            return layout_flex_container(
                measurer,
                node,
                sizing_input,
                inline_size,
                content_box,
                forced_block,
            );
        }

        layout_inline_content(measurer, node, content_box, floats)
    } else {
        0.0
    };

    // Flex's distributed heights keep their existing percentage behavior.
    let (definite_size, containing_block_size) = if matches!(sizing, BoxSizing::Flow(_))
        && let Some(size) = forced_block
    {
        (Some(size), AvailableSize::Indefinite)
    } else {
        let size = forced_block.or_else(|| definite_normal_flow_block_size(sizing_input, mode));
        let basis = size.map_or(AvailableSize::Indefinite, |resolved| {
            AvailableSize::Definite(resolved.content().value())
        });
        (size, basis)
    };
    let containing_block_size = if node.display_behavior() == DisplayBoxBehavior::DocumentRoot {
        constraints.containing_size().block_size()
    } else {
        containing_block_size
    };
    node.child_block_percentage_basis = containing_block_size;
    let children_height = layout_block_children(
        measurer,
        node,
        content_box,
        containing_block_size,
        inline_height,
        floats,
    );

    let block_size = definite_size.unwrap_or_else(|| {
        let flow_height = inline_height + children_height;
        let content_height = local_floats.max_bottom().map_or(flow_height, |bottom| {
            flow_height.max(coordinate(
                bottom - f64::from(content_box.block_start.get()),
            ))
        });
        resolve_block_axis_size(sizing_input, mode, content_height)
    });
    local_floats.finish(node);
    finish_resolved_size(node, inline_size, block_size)
}

fn definite_normal_flow_block_size(
    input: SizeResolutionInput,
    mode: NormalFlowSizingMode,
) -> Option<ResolvedAxisSize> {
    if mode == NormalFlowSizingMode::InlineLevel {
        return None;
    }

    match input.style().block().preferred() {
        StylePreferredSize::Length(_) => {}
        StylePreferredSize::Percentage(_)
            if input
                .constraint_space()
                .containing_size()
                .block_size()
                .is_definite() => {}
        _ => return None,
    }

    Some(resolve_normal_flow_block_size(input, mode, CssPx::ZERO))
}

fn layout_block_children(
    measurer: &dyn TextMeasurer,
    parent: &mut LayoutBox<'_, '_>,
    content_box: FlowContentBox,
    containing_block_size: AvailableSize,
    inline_height: f32,
    floats: &mut FloatContext,
) -> f32 {
    let block_start = SignedCssPx::saturating(content_box.block_start.get() + inline_height);
    // Measure advances locally so projecting a large document offset cannot
    // erase the height of a small child.
    let collapse = parent.block_margin_collapse;
    let mut cursor = BlockFlowMarginCollapseCursor::for_container(collapse.joins_first_child);
    let parent_id = parent.box_id();
    let establishes_containing_block = parent.establishes_containing_block();

    let inline_context = parent.establishes_inline_formatting_context();
    for child in &mut parent.children {
        if child.positioning_scheme().is_absolutely_positioned() {
            let y = if inline_context {
                content_box.block_start
            } else {
                cursor
                    .next_in_flow_block(crate::FlowMargins::zero())
                    .with_origin(block_start)
                    .border_block_start()
            };
            child.absolute_position = Some(crate::absolute::AbsolutePosition::StaticAnchor([
                content_box.inline_start.get(),
                y.get(),
            ]));
        }
        if let FlowParticipation::Float(side) = child.flow_participation() {
            let outer_top = cursor
                .next_in_flow_block(crate::FlowMargins::zero())
                .with_origin(block_start)
                .border_block_start();
            layout_float(
                measurer,
                child,
                content_box,
                containing_block_size,
                outer_top,
                side,
                floats,
            );
        }
        if !is_in_flow_block(child) {
            continue;
        }

        if establishes_containing_block {
            debug_assert_eq!(
                child.containing_block().map(|id| id.box_id()),
                Some(parent_id)
            );
        }

        let margins = child.block_margin_collapse;
        let mut placement = cursor.next_block(margins.start);
        let clear = child.clear_value();
        let clearance = if clear == Clear::None {
            None
        } else {
            let origin = f64::from(block_start.get());
            let hypothetical_top = f64::from(placement.border_block_start().get());
            Some(
                match floats.clear_bottom(clear).map(|bottom| bottom - origin) {
                    Some(bottom) if hypothetical_top < bottom => {
                        let (cleared, amount) = cursor.clear_block(margins.start, bottom);
                        placement = cleared;
                        Clearance::Applied(amount)
                    }
                    _ => Clearance::NotNeeded,
                },
            )
        };
        let y = placement
            .with_origin(block_start)
            .border_block_start()
            .get();
        let inline = normal_flow_child_inline_input(content_box, child, containing_block_size);

        let height = layout_box(
            measurer,
            child,
            inline.border_x,
            y,
            inline.constraints,
            BoxSizing::normal(),
            Some(floats),
        );
        child.clearance = clearance;

        if child.establishes_float_context() || child.is_image() {
            let start = f64::from(inline.border_x);
            let bounds = [start, content_box.inline_end().max(start)];
            let fit = floats.fit(
                bounds,
                f64::from(y),
                [f64::from(child.rect.width), f64::from(height)],
                FloatSide::Left,
            );
            if fit.avoided {
                let dx = coordinate(fit.band.inline[0] - f64::from(inline.border_x));
                let dy = coordinate(fit.top - f64::from(y));
                child.shift_flow_subtree([dx, dy]);
                placement = placement.with_origin(SignedCssPx::saturating(dy));
                record_float_band(child, &fit, f64::from(height));
            }
        }
        child.block_flow_placement = Some(placement.with_origin(block_start));

        cursor.finish_block(
            placement.border_block_start(),
            css_px_from_nonnegative(height, "child block size"),
            margins.end,
            margins.through,
        );
    }

    cursor.content_block_size(collapse.joins_last_child).get()
}

impl FlowContentBox {
    fn inline_end(self) -> f64 {
        f64::from(self.inline_start.get()) + f64::from(self.inline_size.get())
    }
}

fn layout_float(
    measurer: &dyn TextMeasurer,
    child: &mut LayoutBox<'_, '_>,
    containing: FlowContentBox,
    containing_block_size: AvailableSize,
    outer_top: SignedCssPx,
    side: FloatSide,
    floats: &mut FloatContext,
) {
    let inline = normal_flow_child_inline_input(containing, child, containing_block_size);
    layout_box(
        measurer,
        child,
        0.0,
        0.0,
        inline.constraints,
        BoxSizing::normal(),
        None,
    );

    let margins = child.flow_margins();
    let [left, right, top, bottom] = [
        margins.left(),
        margins.right(),
        margins.top(),
        margins.bottom(),
    ]
    .map(|px| f64::from(px.get()));
    let width = (f64::from(child.rect.width) + left + right).max(0.0);
    let height = (f64::from(child.rect.height) + top + bottom).max(0.0);
    let mut y = f64::from(outer_top.get().max(containing.block_start.get()));
    if let Some(previous_top) = floats.latest_top() {
        y = y.max(previous_top);
    }
    let clear = child.clear_value();
    if clear != Clear::None {
        child.clearance = Some(match floats.clear_bottom(clear) {
            Some(bottom) if y < bottom => {
                let amount = SignedCssPx::saturating((bottom - y) as f32);
                y = bottom;
                Clearance::Applied(amount)
            }
            _ => Clearance::NotNeeded,
        });
    }
    let bounds = [
        f64::from(containing.inline_start.get()),
        containing.inline_end(),
    ];
    let fit = floats.fit(bounds, y, [width, height], side);
    let x = match side {
        FloatSide::Left => fit.band.inline[0],
        FloatSide::Right => fit.band.inline[1] - width,
    };
    child.shift_flow_subtree([coordinate(x + left), coordinate(fit.top + top)]);
    floats.push(FloatArea {
        side,
        inline: [x, x + width],
        block: [fit.top, fit.top + height],
    });
    record_float_band(child, &fit, height);
}

fn record_float_band(child: &mut LayoutBox<'_, '_>, fit: &FloatFit, height: f64) {
    child.float_band = Some(Rectangle {
        x: coordinate(fit.band.inline[0] - f64::from(child.rect.x)),
        y: coordinate(fit.top - f64::from(child.rect.y)),
        width: coordinate(fit.band.width()),
        height: coordinate(height),
    });
}

fn layout_inline_content(
    measurer: &dyn TextMeasurer,
    node: &mut LayoutBox<'_, '_>,
    content_box: FlowContentBox,
    floats: &FloatContext,
) -> f32 {
    let content_x = content_box.inline_start.get();
    let content_top = content_box.block_start.get();
    let content_width = content_box.inline_size.get();
    size_replaced_inline_children(measurer, node, content_x, content_top, content_width);
    prelayout_inline_blocks(measurer, node, content_box, false);

    if !node.establishes_inline_formatting_context() {
        return 0.0;
    }

    // Measure the full inline stack in local coordinates. Its natural size
    // is independent of the projected line positions and any paint limit.
    let block_rect = Rectangle {
        x: content_x,
        y: content_top,
        width: content_width,
        height: 0.0,
    };
    let line_floats = floats.exclusions_for_inline(block_rect);
    node.line_floats = line_floats.for_replay();
    let tokens = collect_inline_tokens_for_block_layout(node);
    if tokens.is_empty() {
        return 0.0;
    }
    measure_document_lines(measurer, block_rect, node.style, tokens, line_floats)
}

fn prelayout_inline_blocks(
    measurer: &dyn TextMeasurer,
    parent: &mut LayoutBox<'_, '_>,
    content_box: FlowContentBox,
    through_wrapper: bool,
) {
    use crate::InlineFormattingParticipation::{AtomicInline, InlineContainer};

    for child in &mut parent.children {
        if !participates_in_parent_normal_flow(child) {
            continue;
        }

        match (child.kind, child.inline_formatting_participation()) {
            (BoxKind::Inline, InlineContainer) => {
                prelayout_inline_blocks(measurer, child, content_box, true);
            }
            (BoxKind::InlineBlock, AtomicInline)
                if !through_wrapper
                    || child.contains_image
                    || child.display_behavior() == DisplayBoxBehavior::FlexContainer =>
            {
                // This atomic box owns its descendants. Its parent line will
                // place the measured box at the final baseline.
                let inline =
                    normal_flow_child_inline_input(content_box, child, AvailableSize::Indefinite);
                let y = child
                    .flow_margins()
                    .apply_block_start(content_box.block_start);
                layout_box(
                    measurer,
                    child,
                    inline.border_x,
                    y.get(),
                    inline.constraints,
                    BoxSizing::normal(),
                    None,
                );
            }
            _ => {}
        }
    }
}

fn layout_flex_container<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    node: &mut LayoutBox<'style_tree, 'dom>,
    sizing_input: SizeResolutionInput,
    inline_size: ResolvedAxisSize,
    content_box: FlowContentBox,
    forced_block_size: Option<ResolvedAxisSize>,
) -> f32 {
    for child in &mut node.children {
        if child.positioning_scheme().is_absolutely_positioned() {
            child.absolute_position = Some(crate::absolute::AbsolutePosition::StaticAnchor([
                content_box.inline_start.get(),
                content_box.block_start.get(),
            ]));
        }
    }
    let context = FlexFormattingContext::collect(node);
    let item_gap = context.resolve_row_item_gap(Some(inline_size.content()));
    let flex_entries = flex_item_main_axis_entries(measurer, node, content_box, &context);
    let flex_inputs = flex_entries
        .iter()
        .map(|entry| entry.flex_input)
        .collect::<Vec<_>>();
    let raw_layout =
        resolve_flex_main_axis_layout_with_gap(content_box.inline_size, &flex_inputs, item_gap);
    node.flex_container_main_axis = Some(raw_layout.container());

    let mut cursor = 0.0;
    let mut item_layouts = Vec::with_capacity(flex_entries.len());

    for (index, (entry, raw_item)) in flex_entries
        .into_iter()
        .zip(raw_layout.items().iter().copied())
        .enumerate()
    {
        let child = &mut node.children[entry.child_index];
        let target = raw_item.target_main_size();
        let mut image_range = entry.image_range;
        let distributed_inline = if child.is_image() {
            let metrics = entry.sizing_input.style().box_metrics();
            let edges = metrics.image_inline_edges();
            let content = image_flex_content(entry.basis, target, edges, &mut image_range);
            let size = resolve_flex_distributed_inline_size(entry.sizing_input, content);
            ResolvedAxisSize::for_image(size.content(), edges)
        } else {
            // A rounded border cannot reconstruct an unchanged percentage basis.
            let content = if child.contains_image && target == entry.basis.border() {
                entry.basis.content().value()
            } else if child.contains_image {
                let metrics = entry.sizing_input.style().box_metrics();
                flex_wrapper_content(target, metrics.image_inline_edges())
            } else {
                content_size_for_border_width(child, target)
            };
            resolve_flex_distributed_inline_size(entry.sizing_input, content)
        };
        let forced = ForcedAxisSizes {
            inline: Some(distributed_inline),
            block: None,
            image_range,
        };

        if index != 0 {
            cursor += item_gap.get();
        }
        cursor += entry.flex_input.margin_start().get();
        let offset = SignedCssPx::saturating(cursor);
        let final_item = crate::FlexItemMainAxisLayout::new(
            entry.flex_input,
            distributed_inline.border(),
            offset,
        );

        let child_x = SignedCssPx::saturating(content_box.inline_start.get() + offset.get()).get();
        let child_y = child
            .flow_margins()
            .apply_block_start(content_box.block_start)
            .get();
        let child_height = layout_box(
            measurer,
            child,
            child_x,
            child_y,
            entry
                .sizing_input
                .constraint_space()
                .with_available_space(AvailableSpace::new(
                    AvailableSize::Definite(distributed_inline.border()),
                    AvailableSize::Indefinite,
                )),
            BoxSizing::Flow(forced),
            None,
        );

        let margins = child.flow_margins();
        let cross_input = FlexItemCrossAxisInput::default_row_stretch(
            css_px_from_nonnegative(child_height, "flex item hypothetical cross size"),
            margins.block_start(),
            margins.block_end(),
            flex_item_can_stretch_cross_axis(entry.sizing_input),
        );
        item_layouts.push(FlexItemLayoutEntry {
            child_index: entry.child_index,
            sizing_input: entry.sizing_input,
            forced,
            main_layout: final_item,
            cross_input,
        });
        cursor += distributed_inline.border().get() + entry.flex_input.margin_end().get();
    }

    let cross_inputs = item_layouts
        .iter()
        .map(|entry| entry.cross_input)
        .collect::<Vec<_>>();
    let auto_cross_layout = resolve_flex_cross_axis_layout(None, &cross_inputs);
    let block_size = forced_block_size.unwrap_or_else(|| {
        resolve_block_axis_size(
            sizing_input,
            normal_flow_sizing_mode(node),
            auto_cross_layout.container().auto_cross_size().get(),
        )
    });
    let available_cross_size =
        flex_container_available_cross_size(sizing_input, block_size, forced_block_size.is_some());
    let cross_layout = resolve_flex_cross_axis_layout(available_cross_size, &cross_inputs);
    node.flex_container_cross_axis = Some(cross_layout.container());

    for (entry, cross_item) in item_layouts
        .into_iter()
        .zip(cross_layout.items().iter().copied())
    {
        let child = &mut node.children[entry.child_index];
        child.flex_item_main_axis = Some(entry.main_layout);
        let forced = flex_item_forced_sizes(child, &entry, cross_item, block_size.content());
        let offset = cross_item.cross_offset();
        child.flex_item_cross_axis = Some(match forced.block {
            // Stretch keeps the start margin as its offset. Record the actual
            // border target after resolving image content or its wrapper.
            Some(block) if child.contains_image => {
                FlexItemCrossAxisLayout::new(entry.cross_input, block.border(), offset)
            }
            _ => cross_item,
        });
        let child_x = SignedCssPx::saturating(
            content_box.inline_start.get() + entry.main_layout.main_offset().get(),
        )
        .get();
        let child_y = content_box.block_start.get() + offset.get();

        let _ = layout_box(
            measurer,
            child,
            child_x,
            child_y,
            entry
                .sizing_input
                .constraint_space()
                .with_available_space(AvailableSpace::new(
                    AvailableSize::Definite(entry.main_layout.target_main_size()),
                    AvailableSize::Indefinite,
                )),
            BoxSizing::Flow(forced),
            None,
        );
    }

    finish_resolved_size(node, inline_size, block_size)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FlexItemLayoutEntry {
    child_index: usize,
    sizing_input: SizeResolutionInput,
    forced: ForcedAxisSizes,
    main_layout: FlexItemMainAxisLayout,
    cross_input: FlexItemCrossAxisInput,
}

fn flex_container_available_cross_size(
    sizing_input: SizeResolutionInput,
    block_size: ResolvedAxisSize,
    forced_block_size: bool,
) -> Option<CssPx> {
    if forced_block_size {
        return Some(block_size.content().value());
    }

    match (
        sizing_input.style().block().preferred(),
        block_size.content().preferred_reason(),
    ) {
        (
            StylePreferredSize::Length(_) | StylePreferredSize::Percentage(_),
            SizeResolutionReason::DefiniteLength
            | SizeResolutionReason::PercentageOfDefiniteContainingBlock,
        ) => Some(block_size.content().value()),
        _ => None,
    }
}

fn flex_item_can_stretch_cross_axis(sizing_input: SizeResolutionInput) -> bool {
    matches!(
        sizing_input.style().block().preferred(),
        StylePreferredSize::Auto
    )
}

fn flex_item_forced_sizes(
    child: &LayoutBox<'_, '_>,
    entry: &FlexItemLayoutEntry,
    cross_item: FlexItemCrossAxisLayout,
    container_block: UsedAxisSize,
) -> ForcedAxisSizes {
    let mut forced = entry.forced;
    if !cross_item.stretches() {
        return forced;
    }

    let mut target = cross_item.target_cross_size();
    let natural_row = child.contains_image && container_block.is_natural_block_size();
    if natural_row {
        // Compare in the same order as the flex line measurement. Subtracting
        // margins from that rounded sum can move the border in either direction.
        let measured = cross_item.hypothetical_cross_size();
        let outer =
            cross_item.margin_before().get() + measured.get() + cross_item.margin_after().get();
        if outer == container_block.value().get() || target < measured {
            target = measured;
        }
    }
    let block = if let Some(image) = child.image_sizing {
        // Stretch forces the second pass, so it cannot rediscover range loss
        // from the ratio transfer that determined the hypothetical height.
        forced.image_range.include(image.range);
        let metrics = entry.sizing_input.style().box_metrics();
        let edges = metrics.image_block_edges();
        let content = image_flex_content(image.block, target, edges, &mut forced.image_range);
        let size = resolve_flex_distributed_block_size(entry.sizing_input, content);
        ResolvedAxisSize::for_image(size.content(), edges)
    } else if child.contains_image {
        let measured = child.used_content_size.map(|size| size.block().value());
        let metrics = entry.sizing_input.style().box_metrics();
        let distributed = flex_wrapper_content(target, metrics.image_block_edges());
        // A taller peer cannot shrink the measured line. The wrapper's
        // rounded border and the exact sum of its edges can disagree.
        let content = if natural_row
            && let Some(height) = measured
            && (target == cross_item.hypothetical_cross_size() || distributed < height)
        {
            height
        } else {
            distributed
        };
        let size = resolve_flex_distributed_block_size(entry.sizing_input, content);
        // Growth from an automatic row is still natural. A nested row
        // must preserve its children's measured lines on the second pass.
        if natural_row && measured.is_some_and(|height| size.content().value() >= height) {
            size.with_natural_stretch()
        } else {
            size
        }
    } else {
        let content = content_size_for_border_height(child, target);
        resolve_flex_distributed_block_size(entry.sizing_input, content)
    };
    forced.block = Some(block);
    forced
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FlexItemMainAxisEntry {
    child_index: usize,
    sizing_input: SizeResolutionInput,
    basis: ResolvedAxisSize,
    image_range: ImageRange,
    flex_input: FlexItemMainAxisInput,
}

fn flex_item_main_axis_entries(
    measurer: &dyn TextMeasurer,
    node: &LayoutBox<'_, '_>,
    content_box: FlowContentBox,
    context: &FlexFormattingContext,
) -> Vec<FlexItemMainAxisEntry> {
    context
        .items
        .iter()
        .map(|item| {
            let child_index = item.source_index;
            let child = &node.children[child_index];
            let child_inline =
                normal_flow_child_inline_input(content_box, child, AvailableSize::Indefinite);
            let (sizing_input, image_range) =
                size_resolution_input_for_layout_box(measurer, child, child_inline.constraints);
            let basis = resolve_normal_flow_inline_size(
                sizing_input,
                NormalFlowSizingMode::FlexItemMainAxis,
            );
            let basis = if child.is_image() {
                let edges = sizing_input.style().box_metrics().image_inline_edges();
                ResolvedAxisSize::for_image(basis.content(), edges)
            } else {
                basis
            };
            let margins = child.flow_margins();
            let flex_input = FlexItemMainAxisInput::default_row_auto_basis(
                basis.border(),
                margins.inline_start(),
                margins.inline_end(),
            );

            FlexItemMainAxisEntry {
                child_index,
                sizing_input,
                basis,
                image_range,
                flex_input,
            }
        })
        .collect()
}

fn participates_in_parent_normal_flow(node: &LayoutBox<'_, '_>) -> bool {
    node.flow_participation().contributes_to_parent_flow()
}

fn flow_content_box(node: &LayoutBox<'_, '_>, inline: UsedAxisSize) -> FlowContentBox {
    let (inline_start, inline_size) = node.content_inline_box(Some(inline));
    FlowContentBox {
        inline_start: signed_px_from_finite(inline_start, "content inline start"),
        inline_size: css_px_from_nonnegative(inline_size, "content inline size"),
        block_start: signed_px_from_finite(node.content_y(), "content block start"),
    }
}

fn normal_flow_child_inline_input(
    parent_content_box: FlowContentBox,
    child: &LayoutBox<'_, '_>,
    containing_block_size: AvailableSize,
) -> NormalFlowChildInlineInput {
    let margins = child.flow_margins();
    let child_inline = margins.apply_to_child_inline_axis(
        parent_content_box.inline_start,
        parent_content_box.inline_size,
    );
    NormalFlowChildInlineInput {
        border_x: child_inline.border_inline_start().get(),
        constraints: ConstraintSpace::new(
            child.containing_block(),
            AvailableSize::Definite(child_inline.containing_inline_size()),
            containing_block_size,
        )
        .with_available_space(AvailableSpace::new(
            AvailableSize::Definite(child_inline.available_inline_size()),
            AvailableSize::Indefinite,
        )),
    }
}

fn normal_flow_sizing_mode(node: &LayoutBox<'_, '_>) -> NormalFlowSizingMode {
    if node.is_anonymous() {
        return NormalFlowSizingMode::Anonymous;
    }
    if matches!(node.flow_participation(), FlowParticipation::Float(_)) {
        return NormalFlowSizingMode::Float;
    }

    match node.block_formatting_participation() {
        BlockFormattingParticipation::Root => NormalFlowSizingMode::Document,
        BlockFormattingParticipation::BlockLevel => NormalFlowSizingMode::BlockLevel,
        BlockFormattingParticipation::InlineLevel
            if node.flex_formatting_participation() == FlexFormattingParticipation::FlexItem =>
        {
            // The flex container places this item; its own contents need a
            // block extent even when its generated outer role is inline.
            NormalFlowSizingMode::BlockLevel
        }
        BlockFormattingParticipation::InlineLevel => NormalFlowSizingMode::InlineLevel,
        BlockFormattingParticipation::AtomicInline => NormalFlowSizingMode::AtomicInline,
        BlockFormattingParticipation::None => NormalFlowSizingMode::BlockLevel,
    }
}

fn size_resolution_input_for_layout_box(
    measurer: &dyn TextMeasurer,
    node: &LayoutBox<'_, '_>,
    constraint_space: ConstraintSpace,
) -> (SizeResolutionInput, ImageRange) {
    let style = if node.is_anonymous() {
        StyleSizeInputs::auto_zero()
    } else if node.is_image() {
        crate::replaced::size::flex_image_inputs(
            node.style,
            constraint_space.containing_size().inline_size(),
        )
    } else {
        StyleSizeInputs::from_computed_style(node.style)
            .expect("computed style must materialize deterministic sizing inputs")
    };

    let (intrinsic, range) = if node.is_anonymous()
        && node.flex_formatting_participation() != FlexFormattingParticipation::FlexItem
    {
        (IntrinsicSizes::zero(), ImageRange::default())
    } else {
        intrinsic_sizes_for_layout_box(measurer, node)
    };

    // Only an automatic flex basis consumes the intrinsic image width.
    // A definite width gets its range evidence from the actual layout pass.
    let image_range = if style.inline().preferred() == StylePreferredSize::Auto {
        range
    } else {
        ImageRange::default()
    };
    let input = SizeResolutionInput::new(constraint_space, style, intrinsic);
    (input, image_range)
}

fn resolve_block_axis_size(
    input: SizeResolutionInput,
    mode: NormalFlowSizingMode,
    auto_content_height: f32,
) -> ResolvedAxisSize {
    let auto_content_height = CssPx::saturating(auto_content_height);
    resolve_normal_flow_block_size(input, mode, auto_content_height)
}

fn zero_block_axis_size() -> ResolvedAxisSize {
    ResolvedAxisSize::new(
        UsedAxisSize::unconstrained(CssPx::ZERO, SizeResolutionReason::AutoContentBased),
        CssPx::ZERO,
    )
}

fn finish_resolved_size(
    node: &mut LayoutBox<'_, '_>,
    inline_size: ResolvedAxisSize,
    block_size: ResolvedAxisSize,
) -> f32 {
    let height = block_size.border().get();
    node.rect.height = height;
    node.used_content_size = Some(UsedContentSize::new(
        inline_size.content(),
        block_size.content(),
    ));
    height
}

// Deduct all edges before rounding. A residual width can become a large
// image height when a percentage is transferred through an aspect ratio.
fn flex_wrapper_content(target: CssPx, edges: f64) -> CssPx {
    css_px_from_nonnegative(
        (f64::from(target.get()) - edges) as f32,
        "flex wrapper content",
    )
}

fn content_size_for_border_width(node: &LayoutBox<'_, '_>, border_width: CssPx) -> CssPx {
    let bm = node.box_metrics();
    css_px_from_nonnegative(
        border_width.get() - bm.border_left - bm.padding_left - bm.padding_right - bm.border_right,
        "flex item target content size",
    )
}

fn content_size_for_border_height(node: &LayoutBox<'_, '_>, border_height: CssPx) -> CssPx {
    let bm = node.box_metrics();
    css_px_from_nonnegative(
        border_height.get() - bm.border_top - bm.padding_top - bm.padding_bottom - bm.border_bottom,
        "flex item target cross content size",
    )
}

fn css_px_from_nonnegative(value: f32, label: &str) -> CssPx {
    CssPx::new(value.max(0.0)).unwrap_or_else(|| panic!("{label} must be finite: {value}"))
}

fn signed_px_from_finite(value: f32, label: &str) -> SignedCssPx {
    SignedCssPx::new(value).unwrap_or_else(|| panic!("{label} must be finite: {value}"))
}
