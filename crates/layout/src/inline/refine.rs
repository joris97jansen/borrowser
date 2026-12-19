use css::Display;
use html::Node;

use crate::replaced::length::Range as ImageRange;
use crate::replaced::size::image_flex_content;
use crate::{
    AvailableSize, AvailableSpace, BlockFlowMarginCollapseCursor, BlockFormattingParticipation,
    BoxKind, ConstraintSpace, ContainingSize, CssPx, DisplayBoxBehavior,
    FlexFormattingParticipation, FlexItemCrossAxisInput, FlexItemCrossAxisLayout,
    FlexItemMainAxisInput, FlexItemMainAxisLayout, IntrinsicSizes, LayoutBox, NormalFlowSizingMode,
    Rectangle, ResolvedAxisSize, SignedCssPx, SizeResolutionInput, SizeResolutionReason,
    StylePreferredSize, StyleSizeInputs, TextMeasurer, UsedAxisSize, UsedContentSize,
    resolve_flex_cross_axis_layout, resolve_flex_distributed_block_size,
    resolve_flex_distributed_inline_size, resolve_flex_main_axis_layout,
    resolve_normal_flow_block_size, resolve_normal_flow_inline_size,
};

use super::engine::{layout_tokens, measure_image_flow};
use super::intrinsic::intrinsic_sizes_for_layout_box;
use super::options::INLINE_PADDING;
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
    containing_width: f32,
    available_width: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct ForcedAxisSizes {
    inline: Option<ResolvedAxisSize>,
    block: Option<ResolvedAxisSize>,
    image_range: ImageRange,
}

impl ForcedAxisSizes {
    fn none() -> Self {
        Self::default()
    }
}

pub fn refine_layout_with_inline<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    layout_root: &mut LayoutBox<'style_tree, 'dom>,
) {
    let x = layout_root.rect.x;
    let y = layout_root.rect.y;
    let width = layout_root.rect.width;

    let new_height = recompute_block_heights(
        measurer,
        layout_root,
        x,
        y,
        width,
        width,
        ForcedAxisSizes::none(),
    );
    layout_root.rect.height = new_height;
}

fn recompute_block_heights<'style_tree, 'dom>(
    measurer: &dyn TextMeasurer,
    node: &mut LayoutBox<'style_tree, 'dom>,
    x: f32,
    y: f32,
    containing_width: f32,
    available_width: f32,
    forced_sizes: ForcedAxisSizes,
) -> f32 {
    // Position & width are authoritative here
    node.rect.x = x;
    node.rect.y = y;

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

    if node.is_image() {
        let mut image = crate::replaced::size::resolve_image(
            node.style,
            node.replaced_intrinsic.unwrap_or_default(),
            crate::replaced::size::image_space(Some(containing_width), Some(containing_width)),
            node.kind == BoxKind::ReplacedInline,
            [forced_sizes.inline, forced_sizes.block],
        );
        image.range.include(forced_sizes.image_range);
        image.apply(node);
        return node.rect.height;
    }

    let mode = normal_flow_sizing_mode(node);
    let (sizing_input, _) =
        size_resolution_input_for_layout_box(measurer, node, containing_width, available_width);
    let inline_size = forced_sizes
        .inline
        .unwrap_or_else(|| resolve_normal_flow_inline_size(sizing_input, mode));
    node.rect.width = inline_size.border().get();
    let content_box = flow_content_box(node, inline_size.content());

    match node.node.node {
        Node::Document { .. } => {
            let mut block_cursor = BlockFlowMarginCollapseCursor::new(content_box.block_start);

            for child in &mut node.children {
                if !participates_in_parent_normal_flow(child) {
                    continue;
                }

                debug_assert!(
                    participates_in_sibling_margin_collapse(child),
                    "Y3 sibling margin collapse expects validated in-flow block-level children"
                );

                let margins = child.flow_margins();
                let placement = block_cursor.next_in_flow_block(margins);
                child.block_flow_placement = Some(placement);

                let child_inline = normal_flow_child_inline_input(content_box, child);

                let h = recompute_block_heights(
                    measurer,
                    child,
                    child_inline.border_x,
                    placement.border_block_start().get(),
                    child_inline.containing_width,
                    child_inline.available_width,
                    ForcedAxisSizes::none(),
                );

                block_cursor.finish_in_flow_block(
                    placement.border_block_start(),
                    css_px_from_nonnegative(h, "child block size"),
                    margins,
                );
            }

            let auto_content_height = block_cursor.auto_content_block_size().get();
            let block_size = forced_sizes.block.unwrap_or_else(|| {
                resolve_block_axis_size(sizing_input, mode, auto_content_height)
            });
            finish_resolved_size(node, inline_size, block_size)
        }

        Node::Element { element } => {
            let name = element.name();
            // Transitional root-element handling.
            //
            // This is not a UA display-default shortcut. Ordinary element
            // display behavior must come from computed style. Until Milestone W
            // introduces an explicit box-tree/root-box model, the document
            // element acts as the top-level layout container here.
            if !node.is_anonymous()
                && element.namespace() == html::ElementNamespace::Html
                && name.eq_ignore_ascii_case("html")
            {
                // Inline elements: height is 0 at block level.
                if matches!(node.style.display(), Display::Inline) {
                    size_replaced_inline_children(
                        measurer,
                        node,
                        content_box.inline_start.get(),
                        content_box.block_start.get(),
                        content_box.inline_size.get(),
                    );

                    let block_size = forced_sizes.block.unwrap_or_else(zero_block_axis_size);
                    return finish_resolved_size(node, inline_size, block_size);
                }
            }

            // --- Block-level element: inline content + block children + padding ---

            let content_x = content_box.inline_start.get();
            let content_width = content_box.inline_size.get();

            // Content box top (used as the baseline for inline layout)
            let content_top = content_box.block_start.get();

            if matches!(node.display_behavior(), DisplayBoxBehavior::FlexContainer) {
                return layout_flex_container(
                    measurer,
                    node,
                    sizing_input,
                    inline_size,
                    content_box,
                    forced_sizes.block,
                );
            }

            // 1) Layout inline-block children so we know their sizes.
            size_replaced_inline_children(measurer, node, content_x, content_top, content_width);

            prelayout_inline_blocks(measurer, node, content_box, false);

            // 2) Inline content (text + inline-block boxes) via the inline engine,
            //    using layout-based inline token enumeration in DOM order.
            let mut inline_height = 0.0;

            if node.establishes_inline_formatting_context() {
                // Collect inline tokens directly from the layout tree, in DOM order.
                let tokens = collect_inline_tokens_for_block_layout(node);

                if !tokens.is_empty() {
                    // Preserve the existing text-only measurement window.
                    // Natural image flow has no synthetic bottom clip.
                    let block_rect = Rectangle {
                        x: content_x,
                        y: content_top,
                        width: content_width,
                        height: if node.contains_image {
                            0.0
                        } else {
                            1_000_000.0
                        },
                    };
                    if node.contains_image {
                        // Projected line rectangles can lose small advances at
                        // large offsets. Use the accumulated relative extent.
                        inline_height =
                            measure_image_flow(measurer, block_rect, node.style, tokens);
                    } else {
                        let lines = layout_tokens(measurer, block_rect, node.style, tokens);
                        if let Some(last) = lines.last() {
                            let last_bottom = last.rect.y + last.rect.height;
                            inline_height = (last_bottom - content_top) + INLINE_PADDING;
                        }
                    }
                }
            }

            // 3) Block children start below content_top + inline content
            let content_start_y = content_top + inline_height;
            let content_start_y = signed_px_from_finite(content_start_y, "content start y");
            let mut block_cursor = BlockFlowMarginCollapseCursor::new(content_start_y);

            for child in &mut node.children {
                // Skip inline-flow participants here; they were accounted for
                // by the inline formatting work above. W6 makes this an
                // explicit generated-box contract instead of inferring it from
                // `BoxKind` alone.
                if participates_in_parent_inline_flow(child)
                    || !participates_in_parent_normal_flow(child)
                {
                    continue;
                }

                debug_assert!(
                    participates_in_sibling_margin_collapse(child),
                    "Y3 sibling margin collapse expects validated in-flow block-level children"
                );

                let margins = child.flow_margins();
                let placement = block_cursor.next_in_flow_block(margins);
                child.block_flow_placement = Some(placement);

                let child_inline = normal_flow_child_inline_input(content_box, child);

                let h = recompute_block_heights(
                    measurer,
                    child,
                    child_inline.border_x,
                    placement.border_block_start().get(),
                    child_inline.containing_width,
                    child_inline.available_width,
                    ForcedAxisSizes::none(),
                );

                block_cursor.finish_in_flow_block(
                    placement.border_block_start(),
                    css_px_from_nonnegative(h, "child block size"),
                    margins,
                );
            }

            let children_height = block_cursor.auto_content_block_size().get();

            // 4) Resolve auto content height through the sizing contract.
            let auto_content_height = inline_height + children_height;
            let block_size = forced_sizes.block.unwrap_or_else(|| {
                resolve_block_axis_size(sizing_input, mode, auto_content_height)
            });
            finish_resolved_size(node, inline_size, block_size)
        }

        Node::Text { .. }
        | Node::Comment { .. }
        | Node::ProcessingInstruction { .. }
        | Node::DocumentType { .. } => unreachable!(
            "non-element leaf boxes do not independently resolve normal-flow used sizes"
        ),
    }
}

fn prelayout_inline_blocks(
    measurer: &dyn TextMeasurer,
    parent: &mut LayoutBox<'_, '_>,
    content_box: FlowContentBox,
    through_wrapper: bool,
) {
    use crate::InlineFormattingParticipation::{AtomicInline, InlineContainer};

    // An inline flex item can start this pass as an InlineContainer.
    // Only recursive traversal through wrappers is limited to in-flow images.
    for child in &mut parent.children {
        let image_in_flow = child.contains_image && participates_in_parent_normal_flow(child);
        match (child.kind, child.inline_formatting_participation()) {
            (BoxKind::Inline, InlineContainer) if image_in_flow => {
                prelayout_inline_blocks(measurer, child, content_box, true);
            }
            (BoxKind::InlineBlock, AtomicInline) if !through_wrapper || image_in_flow => {
                // This atomic box owns its descendants. Its parent line will
                // place the measured box at the final baseline.
                let inline = normal_flow_child_inline_input(content_box, child);
                let y = child
                    .flow_margins()
                    .apply_block_start(content_box.block_start);
                recompute_block_heights(
                    measurer,
                    child,
                    inline.border_x,
                    y.get(),
                    inline.containing_width,
                    inline.available_width,
                    ForcedAxisSizes::none(),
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
    let flex_entries = flex_item_main_axis_entries(measurer, node, content_box);
    let flex_inputs = flex_entries
        .iter()
        .map(|entry| entry.flex_input)
        .collect::<Vec<_>>();
    let raw_layout = resolve_flex_main_axis_layout(content_box.inline_size, &flex_inputs);
    node.flex_container_main_axis = Some(raw_layout.container());

    let mut cursor = 0.0;
    let mut item_layouts = Vec::with_capacity(flex_entries.len());

    for (entry, raw_item) in flex_entries
        .into_iter()
        .zip(raw_layout.items().iter().copied())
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

        cursor += entry.flex_input.margin_start().get();
        let offset = signed_px_from_finite(cursor, "flex item final main offset");
        let final_item = crate::FlexItemMainAxisLayout::new(
            entry.flex_input,
            distributed_inline.border(),
            offset,
        );

        let child_x = content_box.inline_start.get() + offset.get();
        let child_y = child
            .flow_margins()
            .apply_block_start(content_box.block_start)
            .get();
        let child_height = recompute_block_heights(
            measurer,
            child,
            child_x,
            child_y,
            content_box.inline_size.get(),
            distributed_inline.border().get(),
            forced,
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
        let child_x = content_box.inline_start.get() + entry.main_layout.main_offset().get();
        let child_y = content_box.block_start.get() + offset.get();

        let _ = recompute_block_heights(
            measurer,
            child,
            child_x,
            child_y,
            content_box.inline_size.get(),
            entry.main_layout.target_main_size().get(),
            forced,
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
) -> Vec<FlexItemMainAxisEntry> {
    node.children
        .iter()
        .enumerate()
        .filter(|(_, child)| participates_in_parent_flex_layout(child))
        .map(|(child_index, child)| {
            let child_inline = normal_flow_child_inline_input(content_box, child);
            let (sizing_input, image_range) = size_resolution_input_for_layout_box(
                measurer,
                child,
                child_inline.containing_width,
                child_inline.available_width,
            );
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

fn participates_in_parent_flex_layout(node: &LayoutBox<'_, '_>) -> bool {
    node.flow_participation().contributes_to_parent_flow()
        && matches!(
            node.flex_formatting_participation(),
            FlexFormattingParticipation::FlexItem
        )
}

fn participates_in_parent_inline_flow(node: &LayoutBox<'_, '_>) -> bool {
    matches!(
        node.block_formatting_participation(),
        BlockFormattingParticipation::InlineLevel | BlockFormattingParticipation::AtomicInline
    )
}

fn participates_in_parent_normal_flow(node: &LayoutBox<'_, '_>) -> bool {
    node.flow_participation().contributes_to_parent_flow()
}

fn participates_in_sibling_margin_collapse(node: &LayoutBox<'_, '_>) -> bool {
    participates_in_parent_normal_flow(node)
        && matches!(
            node.block_formatting_participation(),
            BlockFormattingParticipation::BlockLevel
        )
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
) -> NormalFlowChildInlineInput {
    let margins = child.flow_margins();
    let child_inline = margins.apply_to_child_inline_axis(
        parent_content_box.inline_start,
        parent_content_box.inline_size,
    );
    NormalFlowChildInlineInput {
        border_x: child_inline.border_inline_start().get(),
        containing_width: child_inline.containing_inline_size().get(),
        available_width: child_inline.available_inline_size().get(),
    }
}

fn normal_flow_sizing_mode(node: &LayoutBox<'_, '_>) -> NormalFlowSizingMode {
    if node.is_anonymous() {
        return NormalFlowSizingMode::Anonymous;
    }

    match node.block_formatting_participation() {
        BlockFormattingParticipation::Root => NormalFlowSizingMode::Document,
        BlockFormattingParticipation::BlockLevel => NormalFlowSizingMode::BlockLevel,
        BlockFormattingParticipation::InlineLevel => NormalFlowSizingMode::InlineLevel,
        BlockFormattingParticipation::AtomicInline => NormalFlowSizingMode::AtomicInline,
        BlockFormattingParticipation::None => NormalFlowSizingMode::BlockLevel,
    }
}

fn size_resolution_input_for_layout_box(
    measurer: &dyn TextMeasurer,
    node: &LayoutBox<'_, '_>,
    containing_width: f32,
    available_width: f32,
) -> (SizeResolutionInput, ImageRange) {
    let containing_inline_size =
        AvailableSize::Definite(CssPx::new(containing_width.max(0.0)).expect("finite width"));
    let available_inline_size =
        AvailableSize::Definite(CssPx::new(available_width.max(0.0)).expect("finite width"));
    let containing_size = ContainingSize::new(
        node.containing_block(),
        containing_inline_size,
        AvailableSize::Indefinite,
    );
    let available_space = AvailableSpace::new(available_inline_size, AvailableSize::Indefinite);
    let constraint_space = ConstraintSpace::from_containing_size(containing_size)
        .with_available_space(available_space);
    let style = if node.is_anonymous() {
        StyleSizeInputs::auto_zero()
    } else if node.is_image() {
        crate::replaced::size::flex_image_inputs(node.style, containing_inline_size)
    } else {
        StyleSizeInputs::from_computed_style(node.style)
            .expect("computed style must materialize deterministic sizing inputs")
    };

    let (intrinsic, range) = if node.is_anonymous() {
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
    let auto_content_height =
        CssPx::new(auto_content_height.max(0.0)).expect("finite auto content height");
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
