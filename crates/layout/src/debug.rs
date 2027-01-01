use std::fmt::Write;

use css::values::{ComputedAdvancedLayoutValue, GridTrackListItem, GridTracks};
use css::{ComputedValue, PropertyId, StyledNode};
use html::Node;

use crate::{
    AnonymousBoxKind, BlockFormattingParticipation, BoxId, BoxKind, BoxSource, ContainingBlockId,
    ContainingBlockReference, DisplayBoxBehavior, FlexFormattingParticipation, FlowParticipation,
    FormattingContextId, FormattingContextKind, FragmentationContext, InlineFormattingContextId,
    InlineFormattingParticipation, LayoutBox, LayoutPhaseInput, LayoutPhaseOutput, ListMarker,
    PositionedContainingBlockId, PositioningScheme, Rectangle, ReplacedKind,
    flex::input::FlexFormattingContext,
    grid::{PlacementPhase, TrackAxis, sizing::AxisLayout},
    replaced::intrinsic::IntrinsicSize,
    sizing::{available_size_debug_label, used_content_size_debug_label},
};

impl<'style_tree, 'dom, 'runtime> LayoutPhaseInput<'style_tree, 'dom, 'runtime> {
    /// Stable debug snapshot for the style-to-layout phase boundary.
    pub fn to_debug_snapshot(&self) -> String {
        let mut out = String::new();
        writeln!(&mut out, "version: 1").expect("write snapshot");
        writeln!(&mut out, "layout-phase-input").expect("write snapshot");
        writeln!(&mut out, "available-width: {:.2}", self.available_width())
            .expect("write snapshot");
        append_print_fragmentainer(&mut out, self.fragmentation_context());
        writeln!(&mut out, "style-root-id: {}", self.style_root().node_id.0)
            .expect("write snapshot");
        writeln!(
            &mut out,
            "style-root: {}",
            node_debug_label(self.style_root().node)
        )
        .expect("write snapshot");
        writeln!(
            &mut out,
            "style-nodes: {}",
            count_styled_nodes(self.style_root())
        )
        .expect("write snapshot");
        writeln!(
            &mut out,
            "has-replaced-info: {}",
            self.replaced_info().is_some()
        )
        .expect("write snapshot");
        out
    }
}

impl<'style_tree, 'dom> LayoutPhaseOutput<'style_tree, 'dom> {
    /// Stable debug snapshot for the layout-to-paint phase boundary.
    pub fn to_debug_snapshot(&self) -> String {
        let mut out = String::new();
        writeln!(&mut out, "version: 1").expect("write snapshot");
        writeln!(&mut out, "layout-phase-output").expect("write snapshot");
        writeln!(&mut out, "viewport-width: {:.2}", self.viewport_width()).expect("write snapshot");
        writeln!(
            &mut out,
            "document-rect: {}",
            rectangle_debug_label(self.document_rect())
        )
        .expect("write snapshot");
        append_print_fragmentainer(&mut out, self.fragmentation_context());
        writeln!(
            &mut out,
            "layout-boxes: {}",
            count_layout_boxes(self.root())
        )
        .expect("write snapshot");
        if !self.out_of_flow_participants().is_empty() {
            writeln!(
                &mut out,
                "out-of-flow-participants: {}",
                self.out_of_flow_participants().len()
            )
            .expect("write snapshot");
            append_out_of_flow_participants_snapshot(&mut out, self.out_of_flow_participants());
        }
        append_layout_box_snapshot(&mut out, self.root(), 0, 0);
        out
    }

    /// Internal AN3 reference geometry and percentage evidence in box order.
    pub fn to_containing_block_debug_snapshot(&self) -> String {
        let mut out = String::from("version: 1\nlayout-containing-blocks\n");
        append_containing_block_snapshot(&mut out, self, self.root());
        out
    }

    /// Internal AN4 flow and visual geometry in generated box order.
    pub fn to_relative_positioning_debug_snapshot(&self) -> String {
        let mut out = String::from("version: 1\nlayout-relative-positioning\n");
        append_relative_positioning_snapshot(&mut out, self.root());
        out
    }

    /// Internal AN9 snapshot of physical fragments and candidate break boundaries.
    pub fn to_fragmentation_debug_snapshot(&self, measurer: &dyn crate::TextMeasurer) -> String {
        use crate::BreakOpportunity;

        let fragments = self.fragments(measurer);
        let mut out = String::from("version: 1\nlayout-fragmentation\n");
        if fragments.context == FragmentationContext::Continuous {
            out.push_str("context: continuous\nfragmentainers: 0\n");
        } else {
            append_print_fragmentainer(&mut out, fragments.context);
        }
        let space_label = |space: Option<crate::BoxId>| {
            space.map_or_else(|| "document".to_owned(), box_id_debug_label)
        };
        for multicol in fragments.multi_columns {
            let (r, g, b, a) = multicol.rule.color;
            writeln!(
                out,
                "multicol owner={} space={} count={} width={:.2} gap={:.2} fill={:?} rule={:.2}/{:?}/rgba({r},{g},{b},{a})",
                box_id_debug_label(multicol.owner),
                space_label(multicol.coordinate_space),
                multicol.used_count,
                multicol.width.get(),
                multicol.gap.get(),
                multicol.fill,
                multicol.rule.width.get(),
                multicol.rule.style,
            ).expect("write snapshot");
            for (index, column) in multicol.columns.iter().enumerate() {
                write!(
                    out,
                    "  column[{index}] rect=({}) start={:?} overflow={} ",
                    rectangle_debug_label(column.rect),
                    column.start,
                    column.is_overflow,
                )
                .expect("write snapshot");
                match &column.contents {
                    crate::ColumnContents::Blocks(children) => {
                        out.push_str("blocks=");
                        for (index, &child) in children.iter().enumerate() {
                            if index > 0 {
                                out.push(',');
                            }
                            out.push_str(&box_id_debug_label(child));
                        }
                    }
                    crate::ColumnContents::Lines(range) => {
                        write!(out, "lines={}..{}", range.start, range.end)
                            .expect("write snapshot");
                    }
                }
                if let Some(rect) = column.rule_before {
                    write!(out, " rule-before=({})", rectangle_debug_label(rect))
                        .expect("write snapshot");
                }
                out.push('\n');
            }
        }
        for fragment in fragments.box_fragments {
            write!(
                out,
                "box-fragment box={} space={} border=({})",
                box_id_debug_label(fragment.source),
                space_label(fragment.coordinate_space),
                rectangle_debug_label(fragment.geometry.border_rect),
            )
            .expect("write snapshot");
            if let Some(clip) = fragment.geometry.overflow_clip {
                write!(out, " {}", clip.as_debug_label()).expect("write snapshot");
            }
            if let Some(controls) = fragment.break_controls {
                write!(
                    out,
                    " break-before={:?} break-after={:?} break-inside={:?}",
                    controls.before, controls.after, controls.inside,
                )
                .expect("write snapshot");
            }
            out.push('\n');
        }
        for inline in fragments.inline_fragments {
            writeln!(
                out,
                "inline-fragments owner={} space={} lines={}",
                box_id_debug_label(inline.owner),
                space_label(inline.coordinate_space),
                inline.lines.len(),
            )
            .expect("write snapshot");
            crate::inline::append_lines_debug(&mut out, &inline.lines);
        }
        for opportunity in fragments.break_opportunities {
            match opportunity {
                BreakOpportunity::BetweenBlocks { previous, next } => writeln!(
                    out,
                    "break-opportunity between-blocks previous={} next={}",
                    box_id_debug_label(previous),
                    box_id_debug_label(next),
                ),
                BreakOpportunity::BetweenLines { owner, next_line } => writeln!(
                    out,
                    "break-opportunity between-lines owner={} next-line={next_line}",
                    box_id_debug_label(owner),
                ),
            }
            .expect("write snapshot");
        }
        out
    }

    /// Internal evidence in layout order. Only typed geometry and decision
    /// labels cross this boundary, never image addresses or DOM strings.
    pub fn to_image_sizing_debug_snapshot(&self) -> String {
        let mut snapshot = ImageSnapshot {
            output: String::from("version: 1\nimage-sizing\n"),
            seen: 0,
            written: 0,
            limited: false,
        };
        snapshot.visit(self.root());
        writeln!(
            snapshot.output,
            "images={} omitted={} limit={}",
            snapshot.seen,
            snapshot.seen - snapshot.written,
            if snapshot.limited {
                "bytes"
            } else if snapshot.seen > 64 {
                "rows"
            } else {
                "none"
            }
        )
        .expect("string write");
        snapshot.output
    }

    /// Stable sizing-focused debug snapshot for normal-flow layout output.
    ///
    /// This surface complements `to_debug_snapshot()` by exposing content-box
    /// geometry, box metrics, flow participation, and the used-size metadata
    /// recorded by the normal-flow sizing pass.
    pub fn to_sizing_debug_snapshot(&self) -> String {
        let mut out = String::new();
        writeln!(&mut out, "version: 1").expect("write snapshot");
        writeln!(&mut out, "layout-sizing-flow").expect("write snapshot");
        writeln!(&mut out, "viewport-width: {:.2}", self.viewport_width()).expect("write snapshot");
        writeln!(
            &mut out,
            "document-rect: {}",
            rectangle_debug_label(self.document_rect())
        )
        .expect("write snapshot");
        writeln!(
            &mut out,
            "layout-boxes: {}",
            count_layout_boxes(self.root())
        )
        .expect("write snapshot");
        if !self.out_of_flow_participants().is_empty() {
            writeln!(
                &mut out,
                "out-of-flow-participants: {}",
                self.out_of_flow_participants().len()
            )
            .expect("write snapshot");
            append_out_of_flow_participants_snapshot(&mut out, self.out_of_flow_participants());
        }
        append_layout_sizing_snapshot(&mut out, self.root(), 0, 0);
        out
    }

    /// Stable debug snapshot for Milestone Y advanced-flow decisions.
    ///
    /// This surface records the semantic layout decisions retained on
    /// `LayoutBox`, including block-flow placement and margin-collapse records.
    /// It must not reconstruct those decisions from final coordinates.
    pub fn to_advanced_flow_debug_snapshot(&self) -> String {
        let mut out = String::new();
        writeln!(&mut out, "version: 1").expect("write snapshot");
        writeln!(&mut out, "layout-advanced-flow").expect("write snapshot");
        writeln!(&mut out, "viewport-width: {:.2}", self.viewport_width()).expect("write snapshot");
        writeln!(
            &mut out,
            "document-rect: {}",
            rectangle_debug_label(self.document_rect())
        )
        .expect("write snapshot");
        writeln!(
            &mut out,
            "layout-boxes: {}",
            count_layout_boxes(self.root())
        )
        .expect("write snapshot");
        if !self.out_of_flow_participants().is_empty() {
            writeln!(
                &mut out,
                "out-of-flow-participants: {}",
                self.out_of_flow_participants().len()
            )
            .expect("write snapshot");
            append_out_of_flow_participants_snapshot(&mut out, self.out_of_flow_participants());
        }
        append_layout_advanced_flow_snapshot(&mut out, self.root(), 0, 0);
        out
    }

    /// Internal evidence of absolute placement in generated tree order.
    pub fn to_absolute_positioning_debug_snapshot(&self) -> String {
        let mut out = String::from("version: 1\nlayout-absolute-positioning\n");
        append_absolute_positioning_snapshot(&mut out, self, self.root());
        out
    }

    /// Internal evidence of viewport placement and static sticky behavior.
    pub fn to_fixed_sticky_positioning_debug_snapshot(&self) -> String {
        let mut out = String::from("version: 1\nlayout-fixed-sticky-positioning\n");
        append_fixed_sticky_positioning_snapshot(&mut out, self, self.root());
        out
    }

    /// Stable snapshot of collected flex inputs, line decisions and used geometry.
    ///
    /// Collection uses the same generated children and computed values as the
    /// geometry pass, including after retained layout is materialized.
    pub fn to_flex_debug_snapshot(&self) -> String {
        let mut out = String::new();
        writeln!(&mut out, "version: 3").expect("write snapshot");
        writeln!(&mut out, "layout-flex").expect("write snapshot");
        writeln!(&mut out, "viewport-width: {:.2}", self.viewport_width()).expect("write snapshot");
        writeln!(
            &mut out,
            "flex-containers: {}",
            count_flex_containers(self.root())
        )
        .expect("write snapshot");
        let mut next_container_index = 0;
        append_layout_flex_snapshot(&mut out, self.root(), &mut next_container_index);
        out
    }
    /// Internal evidence of Grid track sizing, item placement and alignment.
    pub fn to_grid_debug_snapshot(&self) -> String {
        let mut out = String::from("version: 2\nlayout-grid\n");
        append_layout_grid_snapshot(&mut out, self.root(), &mut 0);
        out
    }

    /// Internal evidence of table algorithms, used tracks and slot placement.
    pub fn to_table_debug_snapshot(&self) -> String {
        let mut out = String::from("version: 1\nlayout-table\n");
        append_layout_table_snapshot(&mut out, self.root());
        out
    }
}

fn append_containing_block_snapshot(
    out: &mut String,
    output: &LayoutPhaseOutput<'_, '_>,
    layout: &LayoutBox<'_, '_>,
) {
    let block = output.containing_block_for_box(layout);
    let id = containing_block_reference_debug_label(block.id);
    let origin = block.origin.map_or_else(
        || "unavailable".to_string(),
        |[x, y]| format!("({x:.2},{y:.2})"),
    );
    let unsupported_inline = block.unsupported_inline_ancestor.map_or_else(
        || "none".to_string(),
        |source| format!("b{}", source.index()),
    );
    writeln!(
        out,
        "b{} position={} containing-block={} origin={} width={} height={} percentage-height={} unsupported-inline={}",
        layout.box_id().index(),
        layout.positioning_scheme().as_debug_label(),
        id,
        origin,
        available_size_debug_label(block.inline_size),
        available_size_debug_label(block.block_size),
        available_size_debug_label(block.percentage_block_basis),
        unsupported_inline,
    )
    .expect("write snapshot");
    for child in &layout.children {
        append_containing_block_snapshot(out, output, child);
    }
}

fn containing_block_reference_debug_label(id: ContainingBlockReference) -> String {
    match id {
        ContainingBlockReference::Initial => "initial".to_string(),
        ContainingBlockReference::FixedViewport => "fixed-viewport".to_string(),
        ContainingBlockReference::ContentBox(source) => format!("content:b{}", source.index()),
        ContainingBlockReference::GridArea { grid, item } => {
            format!("grid-area:b{}/b{}", grid.index(), item.index())
        }
        ContainingBlockReference::Column { container, index } => {
            format!("column:b{}/{index}", container.index())
        }
        ContainingBlockReference::PaddingBox(source) => format!("padding:b{}", source.index()),
    }
}

fn count_styled_nodes(node: &StyledNode<'_>) -> usize {
    1 + node
        .children
        .iter()
        .map(|child| count_styled_nodes(child))
        .sum::<usize>()
}

fn append_print_fragmentainer(out: &mut String, context: FragmentationContext) {
    match context {
        FragmentationContext::Continuous => {}
        FragmentationContext::PrintWithoutPage => {
            out.push_str("context: print-without-page\nfragmentainers: 0\n");
        }
        FragmentationContext::SinglePage(page) => {
            out.push_str("context: print-single-page\nfragmentainers: 1\n");
            writeln!(
                out,
                "page-fragment page=1 box=({}) area=({}) breaks=metadata-only",
                rectangle_debug_label(page.page_box()),
                rectangle_debug_label(page.content_area()),
            )
            .expect("write snapshot");
        }
    }
}

fn count_layout_boxes(layout: &LayoutBox<'_, '_>) -> usize {
    1 + layout
        .children
        .iter()
        .map(|child| count_layout_boxes(child))
        .sum::<usize>()
}

fn count_flex_containers(layout: &LayoutBox<'_, '_>) -> usize {
    let self_count = usize::from(matches!(
        layout.display_behavior(),
        DisplayBoxBehavior::FlexContainer
    ));
    self_count
        + layout
            .children
            .iter()
            .map(|child| count_flex_containers(child))
            .sum::<usize>()
}

fn append_out_of_flow_participants_snapshot(
    out: &mut String,
    participants: &[crate::OutOfFlowLayoutParticipant],
) {
    for (index, participant) in participants.iter().enumerate() {
        writeln!(
            out,
            "out-of-flow[{index}]: {}",
            participant.as_debug_label()
        )
        .expect("write snapshot");
    }
}

fn append_relative_positioning_snapshot(out: &mut String, layout: &LayoutBox<'_, '_>) {
    if layout.positioning_scheme() == PositioningScheme::Relative {
        let offset = layout
            .relative_placement
            .offset
            .map_or_else(|| "none".to_owned(), |[x, y]| format!("({x:.2},{y:.2})"));
        let (flow, visual) = if layout.used_content_size.is_some() {
            (layout.flow_border_box(), layout.border_box())
        } else {
            (None, None)
        };
        writeln!(
            out,
            "{} flow={} offset={} visual={}",
            box_id_debug_label(layout.box_id()),
            optional_rectangle_debug_label(flow),
            offset,
            optional_rectangle_debug_label(visual),
        )
        .expect("write snapshot");
    }

    for child in &layout.children {
        append_relative_positioning_snapshot(out, child);
    }
}

fn append_absolute_positioning_snapshot(
    out: &mut String,
    output: &LayoutPhaseOutput<'_, '_>,
    layout: &LayoutBox<'_, '_>,
) {
    if layout.positioning_scheme() == PositioningScheme::Absolute {
        write_absolute_placement(out, output, layout);
    }

    for child in &layout.children {
        append_absolute_positioning_snapshot(out, output, child);
    }
}

fn append_fixed_sticky_positioning_snapshot(
    out: &mut String,
    output: &LayoutPhaseOutput<'_, '_>,
    layout: &LayoutBox<'_, '_>,
) {
    match layout.positioning_scheme() {
        PositioningScheme::Fixed => {
            out.push_str("fixed ");
            write_absolute_placement(out, output, layout);
        }
        PositioningScheme::Sticky => {
            let reference = output.containing_block_for_box(layout);
            let [top, right, bottom, left] = [
                PropertyId::Top,
                PropertyId::Right,
                PropertyId::Bottom,
                PropertyId::Left,
            ]
            .map(|property| layout.style.get(property).value().to_debug_label());
            let (flow, visual) = if layout.used_content_size.is_some() {
                (layout.flow_border_box(), layout.border_box())
            } else {
                (None, None)
            };
            writeln!(
                out,
                "sticky {} containing-block={} scroll-adjustment=deferred insets=(top={top} right={right} bottom={bottom} left={left}) flow={} visual={}",
                box_id_debug_label(layout.box_id()),
                containing_block_reference_debug_label(reference.id),
                optional_rectangle_debug_label(flow),
                optional_rectangle_debug_label(visual),
            )
            .expect("write snapshot");
        }
        _ => {}
    }

    for child in &layout.children {
        append_fixed_sticky_positioning_snapshot(out, output, child);
    }
}

fn write_absolute_placement(
    out: &mut String,
    output: &LayoutPhaseOutput<'_, '_>,
    layout: &LayoutBox<'_, '_>,
) {
    let id = box_id_debug_label(layout.box_id());
    if let Some(crate::absolute::AbsolutePosition::Placed(placement)) = &layout.absolute_position {
        let reference = output.containing_block_for_box(layout);
        let [x, y] = placement.origin;
        let [width, height] = placement.bases;
        let [sx, sy] = placement.static_anchor;
        let [top, right, bottom, left] = placement
            .insets
            .map(|value| value.map_or_else(|| "auto".to_owned(), |value| format!("{value:.2}px")));
        writeln!(
            out,
            "{id} containing-block={} origin=({x:.2},{y:.2}) width={} height={} static=({sx:.2},{sy:.2}) insets=(top={top} right={right} bottom={bottom} left={left}) size={} rect={}",
            containing_block_reference_debug_label(reference.id),
            available_size_debug_label(width),
            available_size_debug_label(height),
            used_content_size_debug_label(layout.used_content_size),
            optional_rectangle_debug_label(layout.border_box()),
        )
        .expect("write snapshot");
    } else {
        writeln!(out, "{id} deferred").expect("write snapshot");
    }
}

fn append_layout_box_snapshot(
    out: &mut String,
    layout: &LayoutBox<'_, '_>,
    index: usize,
    depth: usize,
) -> usize {
    let indent = "  ".repeat(depth);
    let behavior = formatting_display_behavior_debug_label(layout);
    let flex_participation =
        flex_formatting_participation_debug_label(layout.flex_formatting_participation());
    let flex_container_main_axis =
        flex_container_main_axis_debug_label(layout.flex_container_main_axis);
    let flex_item_main_axis = flex_item_main_axis_debug_label(layout.flex_item_main_axis);
    let flex_container_cross_axis =
        flex_container_cross_axis_debug_label(layout.flex_container_cross_axis);
    let flex_item_cross_axis = flex_item_cross_axis_debug_label(layout.flex_item_cross_axis);
    let columns = match layout.column_layout.as_deref().map(|used| &used.flow) {
        Some(crate::multicol::ColumnFlow::Blocks(_)) => " column-flow=blocks",
        Some(crate::multicol::ColumnFlow::Lines) => " column-flow=lines",
        None if layout.establishes_formatting_context()
            == Some(FormattingContextKind::MultiColumn)
            && layout.used_content_size.is_some() =>
        {
            " column-flow=continuous"
        }
        None => "",
    };
    writeln!(
        out,
        "{indent}box[{index}]: box-id={} anchor-id={} source={} node={} kind={}{} cb={} establishes-cb={} position={} flow={} positioned-cb={} establishes-positioned-cb={} fc={} establishes-fc={} block-participation={}{}{}{}{}{}{columns} ifc={} establishes-ifc={} inline-participation={} rect={} overflow={} children={} marker={} replaced={} intrinsic={} style={}",
        box_id_debug_label(layout.box_id()),
        layout.node_id().0,
        layout_box_source_debug_label(layout.source),
        node_debug_label(layout.node.node),
        box_kind_debug_label(layout.kind),
        behavior,
        optional_containing_block_id_debug_label(layout.containing_block()),
        bool_debug_label(layout.establishes_containing_block()),
        positioning_scheme_debug_label(layout.positioning_scheme()),
        flow_participation_debug_label(layout.flow_participation()),
        optional_positioned_containing_block_id_debug_label(layout.positioned_containing_block()),
        bool_debug_label(layout.establishes_positioned_containing_block()),
        optional_formatting_context_id_debug_label(layout.formatting_context()),
        optional_formatting_context_kind_debug_label(layout.establishes_formatting_context()),
        block_formatting_participation_debug_label(layout.block_formatting_participation()),
        flex_participation,
        flex_container_main_axis,
        flex_item_main_axis,
        flex_container_cross_axis,
        flex_item_cross_axis,
        optional_inline_formatting_context_id_debug_label(layout.inline_formatting_context()),
        bool_debug_label(layout.establishes_inline_formatting_context()),
        inline_formatting_participation_debug_label(layout.inline_formatting_participation()),
        optional_rectangle_debug_label(layout.border_box()),
        overflow_debug_label(layout),
        layout.children.len(),
        list_marker_debug_label(layout.list_marker),
        replaced_kind_debug_label(layout.replaced),
        intrinsic_size_debug_label(layout.replaced_intrinsic),
        layout.style.to_boundary_debug_label(),
    )
    .expect("write snapshot");

    let mut next_index = index + 1;
    for child in &layout.children {
        next_index = append_layout_box_snapshot(out, child, next_index, depth + 1);
    }
    next_index
}

fn append_layout_flex_snapshot(
    out: &mut String,
    layout: &LayoutBox<'_, '_>,
    next_container_index: &mut usize,
) {
    if matches!(layout.display_behavior(), DisplayBoxBehavior::FlexContainer) {
        let container_index = *next_container_index;
        *next_container_index += 1;
        let context = FlexFormattingContext::collect(layout);
        let outer = if layout.kind == BoxKind::InlineBlock {
            "inline"
        } else {
            "block"
        };
        let row_gap = layout
            .flex_container_main_axis
            .map(|main| format!("{:.2}px", main.item_gap().get()))
            .unwrap_or_else(|| "none".into());

        writeln!(
            out,
            "container[{container_index}]: box-id={} source={} node={} outer={outer} direction={} wrap={} item-gap={} line-gap={} used-item-gap={row_gap} main=({}) cross=({}) items={} justify-content={} align-content={}",
            box_id_debug_label(layout.box_id()),
            layout_box_source_debug_label(layout.source),
            node_debug_label(layout.node.node),
            advanced_layout_value_label(ComputedAdvancedLayoutValue::FlexDirection(context.direction)),
            advanced_layout_value_label(ComputedAdvancedLayoutValue::FlexWrap(context.wrap)),
            advanced_layout_value_label(ComputedAdvancedLayoutValue::Gap(context.item_gap)),
            advanced_layout_value_label(ComputedAdvancedLayoutValue::Gap(context.line_gap)),
            retained_flex_container_main_axis_debug_label(layout.flex_container_main_axis),
            retained_flex_container_cross_axis_debug_label(layout.flex_container_cross_axis),
            context.items.len(),
            advanced_layout_value_label(ComputedAdvancedLayoutValue::ContentAlignment(context.justify)),
            advanced_layout_value_label(ComputedAdvancedLayoutValue::ContentAlignment(context.align_content)),
        )
        .expect("write snapshot");

        for (item_index, input) in context.items.into_iter().enumerate() {
            let item = &layout.children[input.source_index];
            writeln!(
                out,
                "  item[{item_index}]: box-id={} source={} node={} source-index={} order={} grow={} shrink={} basis={} min-width={} max-width={} main=({}) cross=({}) effective-align-self={} rect={}",
                box_id_debug_label(item.box_id()),
                layout_box_source_debug_label(item.source),
                node_debug_label(item.node.node),
                input.source_index,
                input.order,
                input.grow,
                input.shrink,
                advanced_layout_value_label(ComputedAdvancedLayoutValue::FlexBasis(input.basis)),
                ComputedValue::LengthPercentageOrAuto(input.min_inline).to_debug_label(),
                ComputedValue::LengthPercentageOrNone(input.max_inline).to_debug_label(),
                retained_flex_item_main_axis_debug_label(item.flex_item_main_axis),
                retained_flex_item_cross_axis_debug_label(item.flex_item_cross_axis),
                advanced_layout_value_label(ComputedAdvancedLayoutValue::ItemAlignment(input.alignment)),
                rectangle_debug_label(item.rect),
            )
            .expect("write snapshot");
        }
        for (index, line) in layout.flex_lines.iter().enumerate() {
            writeln!(
                out,
                "  line[{index}]: items={}..{} outer-base={:.2}px initial-free={:.2}px remaining={:.2}px distribution={} cross-size={:.2}px cross-offset={:.2}px",
                line.items.start, line.items.end, line.outer_base, line.initial_free, line.remaining,
                line.distribution.as_debug_label(), line.cross_size.get(), line.cross_offset.get(),
            )
            .expect("write snapshot");
        }
    }

    for child in &layout.children {
        append_layout_flex_snapshot(out, child, next_container_index);
    }
}

fn advanced_layout_value_label(value: ComputedAdvancedLayoutValue) -> String {
    ComputedValue::AdvancedLayout(value).to_debug_label()
}

fn append_layout_table_snapshot(out: &mut String, layout: &LayoutBox<'_, '_>) {
    if let Some(table) = &layout.table_layout {
        let (grid, captions) = crate::table::split_wrapper(&layout.children);
        let [column_gap, row_gap] = table.spacing;
        writeln!(
            out,
            "table: box-id={} source={} algorithm={} spacing=({column_gap:.2},{row_gap:.2}) wrapper={} grid={}",
            box_id_debug_label(layout.box_id()),
            layout_box_source_debug_label(layout.source),
            advanced_layout_value_label(ComputedAdvancedLayoutValue::TableLayout(table.algorithm)),
            rectangle_debug_label(layout.rect),
            rectangle_debug_label(grid.rect),
        )
        .expect("write snapshot");
        for (index, column) in table.columns.iter().enumerate() {
            writeln!(
                out,
                "  column[{index}]: min={:.2} preferred={:.2} used={:.2}",
                column.min, column.preferred, column.used,
            )
            .expect("write snapshot");
        }
        for (index, (height, row)) in table.rows.iter().zip(&table.slots.rows).enumerate() {
            let layout = row.part.get(grid);
            writeln!(
                out,
                "  row[{index}]: box-id={} height={height:.2} rect={}",
                box_id_debug_label(layout.box_id()),
                rectangle_debug_label(layout.rect),
            )
            .expect("write snapshot");
            for cell in &row.cells {
                let child = &layout.children[cell.child];
                writeln!(
                    out,
                    "    cell: box-id={} source={} columns={}..{} rows={index}..{} inset={:.2} rect={}",
                    box_id_debug_label(child.box_id()),
                    layout_box_source_debug_label(child.source),
                    cell.columns.start,
                    cell.columns.end,
                    cell.row_end,
                    child.table_cell_inset,
                    rectangle_debug_label(child.rect),
                )
                .expect("write snapshot");
            }
        }
        for caption in captions {
            writeln!(
                out,
                "  caption: box-id={} side={} rect={}",
                box_id_debug_label(caption.box_id()),
                advanced_layout_value_label(ComputedAdvancedLayoutValue::CaptionSide(
                    crate::table::caption_side(caption)
                )),
                rectangle_debug_label(caption.rect),
            )
            .expect("write snapshot");
        }
    }
    for child in &layout.children {
        append_layout_table_snapshot(out, child);
    }
}

fn append_layout_grid_snapshot(
    out: &mut String,
    layout: &LayoutBox<'_, '_>,
    next_container_index: &mut usize,
) {
    if let Some(grid) = &layout.grid {
        let container_index = *next_container_index;
        *next_container_index += 1;
        let outer = if layout.kind == BoxKind::InlineBlock {
            "inline"
        } else {
            "block"
        };
        writeln!(
            out,
            "container[{container_index}]: box-id={} node={} outer={outer} auto-flow={} packing=sparse items={}",
            box_id_debug_label(layout.box_id()),
            node_debug_label(layout.node.node),
            advanced_layout_value_label(ComputedAdvancedLayoutValue::GridAutoFlow(grid.auto_flow)),
            grid.items.len(),
        )
        .expect("write snapshot");
        append_grid_axis_snapshot(out, "rows", &grid.rows);
        append_grid_axis_snapshot(out, "columns", &grid.columns);
        if let Some(used) = &layout.grid_layout {
            append_grid_used_axis(out, "rows", &used.rows, grid.rows.bounds.start);
            append_grid_used_axis(out, "columns", &used.columns, grid.columns.bounds.start);
        }

        for (index, item) in grid.items.iter().enumerate() {
            let child = &layout.children[item.source_index];
            let source = crate::grid::item_source(child);
            let phase = match item.placement {
                PlacementPhase::Explicit => "explicit",
                PlacementPhase::LockedFlowAxis => "locked-flow-axis",
                PlacementPhase::LockedCrossAxis => "locked-cross-axis",
                PlacementPhase::Automatic => "automatic",
            };
            writeln!(
                out,
                "  item[{index}]: box-id={} source={} node={} source-index={} order={} rows={}..{} columns={}..{} placement={phase}",
                box_id_debug_label(child.box_id()),
                layout_box_source_debug_label(source.source),
                node_debug_label(source.node.node),
                item.source_index,
                item.order,
                item.rows.start,
                item.rows.end,
                item.columns.start,
                item.columns.end,
            )
            .expect("write snapshot");
            if let Some(used) = &layout.grid_layout {
                let item = &used.items[index];
                let Rectangle {
                    x,
                    y,
                    width,
                    height,
                } = child.grid_area.expect("a laid-out Grid item has an area");
                let [inline, block] = item.contributions;
                let block = item.measured.map_or_else(
                    || "unmeasured".to_string(),
                    |_| {
                        format!(
                            "({:.2}/{:.2}/{:.2})",
                            block.minimum, block.min_content, block.max_content
                        )
                    },
                );
                let [justify, align] = item.alignment.map(|value| {
                    advanced_layout_value_label(ComputedAdvancedLayoutValue::ItemAlignment(value))
                });
                let [inline_stretch, block_stretch] = item.stretched;
                let [dx, dy] = item.inset;
                writeln!(
                    out,
                    "    intrinsic inline=({:.2}/{:.2}/{:.2}) block={block} area=({x:.2},{y:.2},{width:.2},{height:.2}) justify-self={justify} align-self={align} stretch=({inline_stretch},{block_stretch}) inset=({dx:.2},{dy:.2}) rect={}",
                    inline.minimum, inline.min_content, inline.max_content,
                    rectangle_debug_label(child.rect),
                )
                .expect("write snapshot");
            }
        }
    }
    for child in &layout.children {
        append_layout_grid_snapshot(out, child, next_container_index);
    }
}

fn append_grid_axis_snapshot(out: &mut String, name: &str, axis: &TrackAxis) {
    let tracks_label = |tracks: &[_]| {
        let tracks = if tracks.is_empty() {
            GridTracks::None
        } else {
            GridTracks::List(
                tracks
                    .iter()
                    .cloned()
                    .map(GridTrackListItem::Track)
                    .collect(),
            )
        };
        advanced_layout_value_label(ComputedAdvancedLayoutValue::GridTracks(tracks))
    };
    let explicit_end = axis.explicit.len();
    writeln!(
        out,
        "  {name}: explicit=0..{explicit_end} tracks={} implicit-before={} implicit-after={} auto-tracks={} gap={}",
        tracks_label(&axis.explicit),
        -axis.bounds.start,
        axis.bounds.end as usize - explicit_end,
        tracks_label(&axis.automatic),
        advanced_layout_value_label(ComputedAdvancedLayoutValue::Gap(axis.gap)),
    )
    .expect("write snapshot");
}

fn append_grid_used_axis(out: &mut String, name: &str, axis: &AxisLayout, first: i32) {
    let basis = axis
        .basis
        .map_or_else(|| "indefinite".to_string(), |size| format!("{size:.2}px"));
    let alignment = advanced_layout_value_label(ComputedAdvancedLayoutValue::ContentAlignment(
        axis.alignment,
    ));
    writeln!(
        out,
        "  used-{name}: sizing-space={basis} gap={:.2}px offset={:.2}px extra-gap={:.2}px alignment={alignment}",
        axis.gap, axis.offset, axis.extra_gap,
    )
    .expect("write snapshot");
    for (index, track) in axis.tracks.iter().enumerate() {
        let logical = first + index as i32;
        writeln!(
            out,
            "    track[{logical}]: start={:.2}px size={:.2}px",
            track.start, track.size
        )
        .expect("write snapshot");
    }
}

fn append_layout_sizing_snapshot(
    out: &mut String,
    layout: &LayoutBox<'_, '_>,
    index: usize,
    depth: usize,
) -> usize {
    let indent = "  ".repeat(depth);
    let metrics = layout.box_metrics();
    let margins = layout.flow_margins();
    let border_rect = layout.flow_border_box();
    let content_rect = border_rect.map(|_| content_box_for_debug(layout));

    writeln!(
        out,
        "{indent}box[{index}]: box-id={} source={} node={} kind={} cb={} position={} flow={} positioned-cb={} block-participation={} inline-participation={} border-box={} content-box={} overflow={} margin={} padding={} border={} used-size={} children={}",
        box_id_debug_label(layout.box_id()),
        layout_box_source_debug_label(layout.source),
        node_debug_label(layout.node.node),
        box_kind_debug_label(layout.kind),
        optional_containing_block_id_debug_label(layout.containing_block()),
        positioning_scheme_debug_label(layout.positioning_scheme()),
        flow_participation_debug_label(layout.flow_participation()),
        optional_positioned_containing_block_id_debug_label(layout.positioned_containing_block()),
        block_formatting_participation_debug_label(layout.block_formatting_participation()),
        inline_formatting_participation_debug_label(layout.inline_formatting_participation()),
        optional_rectangle_debug_label(border_rect),
        optional_rectangle_debug_label(content_rect),
        overflow_debug_label(layout),
        flow_margins_debug_label(margins),
        box_metrics_padding_debug_label(metrics),
        box_metrics_border_debug_label(metrics),
        used_content_size_debug_label(layout.used_content_size),
        layout.children.len(),
    )
    .expect("write snapshot");

    let mut next_index = index + 1;
    for child in &layout.children {
        next_index = append_layout_sizing_snapshot(out, child, next_index, depth + 1);
    }
    next_index
}

fn append_layout_advanced_flow_snapshot(
    out: &mut String,
    layout: &LayoutBox<'_, '_>,
    index: usize,
    depth: usize,
) -> usize {
    let indent = "  ".repeat(depth);
    let border_rect = layout.flow_border_box();
    let content_rect = border_rect.map(|_| content_box_for_debug(layout));
    let block_geometry = layout.block_box_geometry();
    let padding_box = block_geometry.map(|geometry| geometry.padding);
    let margin_box = block_geometry.map(|geometry| geometry.margin);

    write!(
        out,
        "{indent}box[{index}]: box-id={} source={} node={} kind={} cb={} establishes-cb={} position={} flow={} positioned-cb={} establishes-positioned-cb={} fc={} establishes-fc={} block-participation={} inline-participation={} block-flow-placement={} overflow={} margin={} border={} border-box={} content-box={} padding-box={} margin-box={} children={}{}",
        box_id_debug_label(layout.box_id()),
        layout_box_source_debug_label(layout.source),
        node_debug_label(layout.node.node),
        box_kind_debug_label(layout.kind),
        optional_containing_block_id_debug_label(layout.containing_block()),
        bool_debug_label(layout.establishes_containing_block()),
        positioning_scheme_debug_label(layout.positioning_scheme()),
        flow_participation_debug_label(layout.flow_participation()),
        optional_positioned_containing_block_id_debug_label(layout.positioned_containing_block()),
        bool_debug_label(layout.establishes_positioned_containing_block()),
        optional_formatting_context_id_debug_label(layout.formatting_context()),
        optional_formatting_context_kind_debug_label(layout.establishes_formatting_context()),
        block_formatting_participation_debug_label(layout.block_formatting_participation()),
        inline_formatting_participation_debug_label(layout.inline_formatting_participation()),
        block_flow_placement_debug_label(layout),
        overflow_debug_label(layout),
        flow_margins_debug_label(layout.flow_margins()),
        box_metrics_border_debug_label(layout.box_metrics()),
        optional_rectangle_debug_label(border_rect),
        optional_rectangle_debug_label(content_rect),
        optional_rectangle_debug_label(padding_box),
        optional_rectangle_debug_label(margin_box),
        layout.children.len(),
        layout.block_margin_collapse.debug_suffix(),
    )
    .expect("write snapshot");

    if let Some(mut band) = layout.float_band {
        band.x = crate::float::coordinate(f64::from(band.x) + f64::from(layout.rect.x));
        band.y = crate::float::coordinate(f64::from(band.y) + f64::from(layout.rect.y));
        write!(out, " float-band=({})", rectangle_debug_label(band)).expect("write snapshot");
    }
    let clear = match layout.clear_value() {
        css::Clear::None => None,
        css::Clear::Left => Some("left"),
        css::Clear::Right => Some("right"),
        css::Clear::Both => Some("both"),
    };
    if let Some(clear) = clear {
        use crate::float::Clearance;
        let (decision, amount) = match layout.clearance {
            Some(Clearance::Applied(amount)) => ("applied", amount.get()),
            Some(Clearance::NotNeeded) => ("not-needed", 0.0),
            None => ("ignored", 0.0),
        };
        write!(
            out,
            " clearance=(clear={clear} decision={decision} amount={amount:.2}px)"
        )
        .expect("write snapshot");
    }
    out.push('\n');

    let mut next_index = index + 1;
    for child in &layout.children {
        next_index = append_layout_advanced_flow_snapshot(out, child, next_index, depth + 1);
    }
    next_index
}

pub(super) fn box_id_debug_label(id: BoxId) -> String {
    format!("b{}", id.index())
}

fn optional_containing_block_id_debug_label(id: Option<ContainingBlockId>) -> String {
    id.map(|id| box_id_debug_label(id.box_id()))
        .unwrap_or_else(|| "none".to_string())
}

fn optional_positioned_containing_block_id_debug_label(
    id: Option<PositionedContainingBlockId>,
) -> String {
    id.map(|id| box_id_debug_label(id.box_id()))
        .unwrap_or_else(|| "none".to_string())
}

fn positioning_scheme_debug_label(scheme: PositioningScheme) -> &'static str {
    scheme.as_debug_label()
}

fn flow_participation_debug_label(participation: FlowParticipation) -> &'static str {
    participation.as_debug_label()
}

fn optional_formatting_context_id_debug_label(id: Option<FormattingContextId>) -> String {
    id.map(|id| box_id_debug_label(id.box_id()))
        .unwrap_or_else(|| "none".to_string())
}

fn optional_formatting_context_kind_debug_label(
    kind: Option<FormattingContextKind>,
) -> &'static str {
    match kind {
        Some(FormattingContextKind::Block) => "block",
        Some(FormattingContextKind::Flex) => "flex",
        Some(FormattingContextKind::Grid) => "grid",
        Some(FormattingContextKind::Table) => "table",
        Some(FormattingContextKind::MultiColumn) => "multi-column",
        None => "none",
    }
}

fn block_formatting_participation_debug_label(
    participation: BlockFormattingParticipation,
) -> &'static str {
    match participation {
        BlockFormattingParticipation::Root => "root",
        BlockFormattingParticipation::BlockLevel => "block-level",
        BlockFormattingParticipation::InlineLevel => "inline-level",
        BlockFormattingParticipation::AtomicInline => "atomic-inline",
        BlockFormattingParticipation::None => "none",
    }
}

fn flex_formatting_participation_debug_label(participation: FlexFormattingParticipation) -> String {
    match participation {
        FlexFormattingParticipation::None => String::new(),
        FlexFormattingParticipation::FlexItem => " flex-participation=flex-item".to_string(),
    }
}

fn flex_container_main_axis_debug_label(
    layout: Option<crate::FlexContainerMainAxisLayout>,
) -> String {
    layout
        .map(|layout| format!(" flex-main-axis=({})", layout.as_debug_label()))
        .unwrap_or_default()
}

fn retained_flex_container_main_axis_debug_label(
    layout: Option<crate::FlexContainerMainAxisLayout>,
) -> String {
    layout
        .map(|layout| layout.as_debug_label())
        .unwrap_or_else(|| "none".to_string())
}

fn flex_item_main_axis_debug_label(layout: Option<crate::FlexItemMainAxisLayout>) -> String {
    layout
        .map(|layout| format!(" flex-item-main-axis=({})", layout.as_debug_label()))
        .unwrap_or_default()
}

fn retained_flex_item_main_axis_debug_label(
    layout: Option<crate::FlexItemMainAxisLayout>,
) -> String {
    layout
        .map(|layout| layout.as_debug_label())
        .unwrap_or_else(|| "none".to_string())
}

fn flex_container_cross_axis_debug_label(
    layout: Option<crate::FlexContainerCrossAxisLayout>,
) -> String {
    layout
        .map(|layout| format!(" flex-cross-axis=({})", layout.as_debug_label()))
        .unwrap_or_default()
}

fn retained_flex_container_cross_axis_debug_label(
    layout: Option<crate::FlexContainerCrossAxisLayout>,
) -> String {
    layout
        .map(|layout| layout.as_debug_label())
        .unwrap_or_else(|| "none".to_string())
}

fn flex_item_cross_axis_debug_label(layout: Option<crate::FlexItemCrossAxisLayout>) -> String {
    layout
        .map(|layout| format!(" flex-item-cross-axis=({})", layout.as_debug_label()))
        .unwrap_or_default()
}

fn retained_flex_item_cross_axis_debug_label(
    layout: Option<crate::FlexItemCrossAxisLayout>,
) -> String {
    layout
        .map(|layout| layout.as_debug_label())
        .unwrap_or_else(|| "none".to_string())
}

fn optional_inline_formatting_context_id_debug_label(
    id: Option<InlineFormattingContextId>,
) -> String {
    id.map(|id| box_id_debug_label(id.box_id()))
        .unwrap_or_else(|| "none".to_string())
}

fn inline_formatting_participation_debug_label(
    participation: InlineFormattingParticipation,
) -> &'static str {
    match participation {
        InlineFormattingParticipation::None => "none",
        InlineFormattingParticipation::InlineContainer => "inline-container",
        InlineFormattingParticipation::TextRun => "text-run",
        InlineFormattingParticipation::AtomicInline => "atomic-inline",
    }
}

fn bool_debug_label(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

pub(super) fn layout_box_source_debug_label(source: BoxSource<'_, '_>) -> String {
    match source {
        BoxSource::EmptyRoot => "empty-root".to_string(),
        BoxSource::DomNode(node) => format!("dom({})", node.node_id.0),
        BoxSource::Anonymous { parent, kind } => {
            format!(
                "anonymous-{}(anchor={})",
                anonymous_box_kind_debug_label(kind),
                parent.node_id.0
            )
        }
        BoxSource::Marker { list_item } => format!("marker(anchor={})", list_item.node_id.0),
    }
}

fn anonymous_box_kind_debug_label(kind: AnonymousBoxKind) -> &'static str {
    match kind {
        AnonymousBoxKind::Block => "block",
        AnonymousBoxKind::Inline => "inline",
        AnonymousBoxKind::GridItem => "grid-item",
        AnonymousBoxKind::Table(part) => part.as_debug_label(),
    }
}

pub(crate) fn node_debug_label(node: &Node) -> String {
    match node {
        Node::Document { .. } => "document".to_string(),
        Node::Element { element } => format!("element(\"{}\")", element.name()),
        Node::Text { text, .. } => format!("text(\"{}\")", text.escape_default()),
        Node::Comment { text, .. } => format!("comment(\"{}\")", text.escape_default()),
        Node::ProcessingInstruction {
            processing_instruction,
        } => format!(
            "processing-instruction(target=\"{}\", data=\"{}\")",
            processing_instruction.target().escape_default(),
            processing_instruction.data().escape_default()
        ),
        Node::DocumentType { name, .. } => match name {
            Some(name) => format!("doctype(\"{}\")", name.escape_default()),
            None => "doctype".to_string(),
        },
    }
}

pub(crate) fn box_kind_debug_label(kind: BoxKind) -> &'static str {
    match kind {
        BoxKind::Block => "block",
        BoxKind::Inline => "inline",
        BoxKind::InlineBlock => "inline-block",
        BoxKind::ReplacedInline => "replaced-inline",
    }
}

fn formatting_display_behavior_debug_label(layout: &LayoutBox<'_, '_>) -> String {
    let label = match layout.display_behavior() {
        DisplayBoxBehavior::FlexContainer => "flex-container",
        DisplayBoxBehavior::GridContainer => "grid-container",
        DisplayBoxBehavior::Table(part) => part.as_debug_label(),
        _ => return String::new(),
    };
    format!(" behavior={label}")
}

pub(crate) fn list_marker_debug_label(marker: Option<ListMarker>) -> String {
    match marker {
        None => "none".to_string(),
        Some(ListMarker::Unordered) => "unordered".to_string(),
        Some(ListMarker::Ordered(value)) => format!("ordered({value})"),
    }
}

pub(crate) fn replaced_kind_debug_label(replaced: Option<ReplacedKind>) -> String {
    match replaced {
        None => "none".to_string(),
        Some(ReplacedKind::Img) => "img".to_string(),
        Some(ReplacedKind::InputText) => "input-text".to_string(),
        Some(ReplacedKind::TextArea) => "textarea".to_string(),
        Some(ReplacedKind::InputCheckbox) => "input-checkbox".to_string(),
        Some(ReplacedKind::InputRadio) => "input-radio".to_string(),
        Some(ReplacedKind::Select) => "select".to_string(),
        Some(ReplacedKind::Button) => "button".to_string(),
    }
}

pub(crate) fn intrinsic_size_debug_label(size: Option<IntrinsicSize>) -> String {
    match size {
        None => "none".to_string(),
        Some(size) => {
            let px = |index: usize| {
                size.dimensions()
                    .map_or_else(|| "none".into(), |v| format!("{:.2}px", v[index]))
            };
            let ratio = size.ratio().map_or_else(
                || "none".into(),
                |[w, h]| format!("{:.4}", f64::from(w) / f64::from(h)),
            );
            format!("w={} h={} ratio={ratio}", px(0), px(1))
        }
    }
}

pub(crate) fn rectangle_debug_label(rect: Rectangle) -> String {
    format!(
        "x={:.2} y={:.2} w={:.2} h={:.2}",
        rect.x, rect.y, rect.width, rect.height
    )
}

fn optional_rectangle_debug_label(rect: Option<Rectangle>) -> String {
    rect.map(rectangle_debug_label)
        .unwrap_or_else(|| "none".to_string())
}

pub(crate) fn content_box_for_debug(layout: &LayoutBox<'_, '_>) -> Rectangle {
    let (x, width) = layout.content_x_and_width();
    Rectangle {
        x,
        y: layout.content_y(),
        width,
        height: layout.content_height(),
    }
}

fn overflow_debug_label(layout: &LayoutBox<'_, '_>) -> String {
    let clip = layout
        .overflow_clip()
        .map(|clip| rectangle_debug_label(clip.rect()))
        .unwrap_or_else(|| "none".to_string());
    format!(
        "policy=({}) clip={}",
        layout.overflow_policy().as_debug_label(),
        clip
    )
}

fn block_flow_placement_debug_label(layout: &LayoutBox<'_, '_>) -> String {
    layout
        .block_flow_placement()
        .map(|placement| format!("({})", placement.as_debug_label()))
        .unwrap_or_else(|| "none".to_string())
}

fn flow_margins_debug_label(margins: crate::FlowMargins) -> String {
    margins.as_debug_label()
}

fn box_metrics_padding_debug_label(metrics: css::BoxMetrics) -> String {
    format!(
        "(top={:.2}px right={:.2}px bottom={:.2}px left={:.2}px)",
        metrics.padding_top, metrics.padding_right, metrics.padding_bottom, metrics.padding_left
    )
}

fn box_metrics_border_debug_label(metrics: css::BoxMetrics) -> String {
    format!(
        "(top={:.2}px right={:.2}px bottom={:.2}px left={:.2}px)",
        metrics.border_top, metrics.border_right, metrics.border_bottom, metrics.border_left
    )
}

struct ImageSnapshot {
    output: String,
    seen: usize,
    written: usize,
    limited: bool,
}

impl ImageSnapshot {
    fn visit(&mut self, node: &LayoutBox<'_, '_>) {
        if let Some(size) = node.image_sizing {
            let index = self.seen;
            self.seen += 1;
            if index < 64 && !self.limited {
                let mut row = ImageRow(String::with_capacity(1024));
                let w = size.inline.content();
                let h = size.block.content();
                let result = writeln!(
                    row,
                    "image[{index}] mode={:?} input={:?} fallback={:?} hints={:?} ratio={:?} transfer={:?} basis={:?} preferred={:?}x{:?} reasons={}/{} constraint={} bounded={} unavailable={} content={:?}x{:?} border={:?}x{:?}",
                    node.kind,
                    node.replaced_intrinsic,
                    size.fallback,
                    node.style.image_hint_axes(),
                    size.ratio,
                    size.transferred,
                    size.basis,
                    w.preferred_value().get(),
                    h.preferred_value().get(),
                    w.preferred_reason().as_debug_label(),
                    h.preferred_reason().as_debug_label(),
                    w.applied_constraint().as_debug_label(),
                    size.range.bounded,
                    size.range.unavailable,
                    w.value().get(),
                    h.value().get(),
                    size.inline.border().get(),
                    size.block.border().get(),
                );
                if result.is_ok() && self.output.len() + row.0.len() <= 15 * 1024 {
                    self.output.push_str(&row.0);
                    self.written += 1;
                } else {
                    self.limited = true;
                }
            }
        }
        for child in &node.children {
            self.visit(child);
        }
    }
}

struct ImageRow(String);

impl Write for ImageRow {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        if text.len() > 1024 - self.0.len() {
            return Err(std::fmt::Error);
        }
        self.0.push_str(text);
        Ok(())
    }
}
