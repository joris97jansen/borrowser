use std::sync::Arc;

use css::StyledNode;

use crate::margin_collapse::BlockMarginCollapse;
use crate::{
    AvailableSize, BoxId, BoxSource, BoxTree, FormattingContextKind, LayoutBox, LayoutPhaseInput,
    LayoutPhaseOutput, OverflowKeyword, OverflowPolicy, Rectangle, ReplacedElementInfoProvider,
    TextMeasurer,
};

/// Compute block layout for a style tree.
/// - `root` is the style-tree root (usually the document node)
/// - `page_width` is the available content width in px
/// - `measurer` is used to measure text during inline layout
pub fn layout_block_tree<'style_tree, 'dom>(
    root: &'style_tree StyledNode<'dom>,
    page_width: f32,
    measurer: &dyn TextMeasurer,
    replaced_info: Option<&dyn ReplacedElementInfoProvider>,
) -> LayoutBox<'style_tree, 'dom> {
    layout_document(LayoutPhaseInput::new(
        root,
        page_width,
        measurer,
        replaced_info,
    ))
    .into_root()
}

/// Run the layout phase using an explicit structured handoff model.
pub fn layout_document<'style_tree, 'dom>(
    input: LayoutPhaseInput<'style_tree, 'dom, '_>,
) -> LayoutPhaseOutput<'style_tree, 'dom> {
    // 1) Build the layout tree structure (no real geometry yet).
    let box_tree = BoxTree::generate(input.style_root(), input.replaced_info());
    let initial = input.initial_containing_block();
    let mut root_box =
        layout_box_from_generated_tree(&box_tree, box_tree.root_id(), initial.width().get(), false);

    // 2) Resolve normal flow, then place positioned boxes against used references.
    crate::inline::refine_layout_with_containing_block(input.measurer(), &mut root_box, initial);

    LayoutPhaseOutput::with_initial_containing_block(
        root_box,
        input.available_width(),
        initial,
        input.fragmentation_context(),
    )
}

fn layout_box_from_generated_tree<'style_tree, 'dom>(
    box_tree: &BoxTree<'style_tree, 'dom>,
    box_id: BoxId,
    width: f32,
    ancestor_deferred: bool,
) -> LayoutBox<'style_tree, 'dom> {
    let box_node = box_tree.node(box_id);
    let source = box_node.source();
    let styled = source.anchor_styled_node();
    let positioning_deferred =
        ancestor_deferred || box_node.flow_participation().out_of_flow_kind().is_some();
    let children_boxes: Vec<_> = box_node
        .children()
        .iter()
        .map(|child| layout_box_from_generated_tree(box_tree, *child, width, positioning_deferred))
        .collect();

    // Keep the normal inline projection seed. A deferred subtree has no
    // geometry input until a positioning pass lays it out.
    let rect = Rectangle {
        x: 0.0,
        y: 0.0,
        width: if positioning_deferred { 0.0 } else { width },
        height: 0.0,
    };

    // A positioned subtree keeps its own image evidence. Only in-flow
    // children can change how the parent measures and replays its lines.
    let has_image_child = children_boxes.iter().any(|child| {
        child.contains_image && child.flow_participation().contributes_to_parent_flow()
    });

    let grid = (box_node.establishes_formatting_context() == Some(FormattingContextKind::Grid))
        .then(|| {
            Arc::new(crate::grid::GridFormattingContext::place(
                box_node.style(),
                &children_boxes,
            ))
        });

    let table_grid =
        box_node.display_behavior() == crate::DisplayBoxBehavior::Table(crate::TableBoxKind::Grid);
    let styled_table_grid = table_grid
        && box_node
            .parent()
            .is_some_and(|parent| box_tree.node(parent).direct_node_id().is_some());

    LayoutBox {
        box_id: box_node.id(),
        kind: box_node.kind(),
        display_behavior: box_node.display_behavior(),
        style: box_node.style(),
        source,
        node: styled,
        rect,
        relative_placement: Default::default(),
        positioning_deferred,
        absolute_position: None,
        image_sizing: None,
        contains_image: matches!(
            box_node.replaced_presentation(),
            Some(crate::ReplacedElementPresentation::Image(_))
        ) || has_image_child,
        children: children_boxes,
        containing_block: box_node.containing_block(),
        establishes_containing_block: box_node.establishes_containing_block(),
        positioning_scheme: box_node.positioning_scheme(),
        flow_participation: box_node.flow_participation(),
        positioned_containing_block: box_node.positioned_containing_block(),
        establishes_positioned_containing_block: box_node.establishes_positioned_containing_block(),
        formatting_context: box_node.formatting_context(),
        establishes_formatting_context: box_node.establishes_formatting_context(),
        block_formatting_participation: box_node.block_formatting_participation(),
        flex_formatting_participation: box_node.flex_formatting_participation(),
        inline_formatting_context: box_node.inline_formatting_context(),
        establishes_inline_formatting_context: box_node.establishes_inline_formatting_context(),
        inline_formatting_participation: box_node.inline_formatting_participation(),
        flex_container_main_axis: None,
        flex_item_main_axis: None,
        flex_container_cross_axis: None,
        flex_item_cross_axis: None,
        flex_lines: Box::default(),
        grid,
        grid_layout: None,
        grid_area: None,
        table_layout: None,
        column_layout: None,
        styled_table_grid,
        table_cell_inset: 0.0,
        first_flow_baseline: None,
        list_marker: box_node.list_marker(),
        replaced: box_node.replaced(),
        replaced_presentation: box_node.replaced_presentation().cloned(),
        replaced_intrinsic: box_node.replaced_intrinsic(),
        used_content_size: None,
        child_block_percentage_basis: AvailableSize::Indefinite,
        line_floats: None,
        float_band: None,
        clearance: None,
        block_flow_placement: None,
        block_margin_collapse: BlockMarginCollapse::default(),
        overflow_policy: if styled_table_grid
            || (!matches!(source, BoxSource::Anonymous { .. })
                && box_node.display_behavior()
                    != crate::DisplayBoxBehavior::Table(crate::TableBoxKind::Wrapper))
        {
            OverflowPolicy::from_css_overflow(styled.style.overflow())
        } else {
            OverflowPolicy::uniform(OverflowKeyword::Visible)
        },
    }
}
