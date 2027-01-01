use css::values::{
    AlignmentDistribution, ContentAlignment, FlexBasis, IntrinsicSizeKeyword, ItemAlignment,
    OverflowAlignment,
};

use super::{
    BoxSizing, FlowContentBox, ForcedAxisSizes, definite_normal_flow_block_size,
    finish_resolved_size, layout_box, normal_flow_child_inline_input, normal_flow_sizing_mode,
    resolve_block_axis_size, size_resolution_input_for_layout_box,
};
use crate::flex::{
    FlexContainerCrossAxisLayout, FlexContainerMainAxisLayout, FlexCrossAxis,
    FlexCrossAxisAlignment, FlexFreeSpaceDistribution, FlexItemCrossAxisInput,
    FlexItemCrossAxisLayout, FlexItemMainAxisInput, FlexItemMainAxisLayout,
    input::{FlexFormattingContext, FlexItem, definite_inline_basis, length_basis, resolve_gap},
    lines::{self, MainItem},
};
use crate::replaced::{
    length::{LIMIT, Range as ImageRange},
    size::{flex_image_basis, image_flex_content},
};
use crate::sizing::axis_constraints;
use crate::{
    AvailableSize, AxisSizeConstraints, CssPx, LayoutBox, NormalFlowSizingMode, ResolvedAxisSize,
    SignedCssPx, SizeAxis, SizeResolutionInput, StylePreferredSize, TextMeasurer, UsedAxisSize,
    resolve_flex_distributed_block_size, resolve_flex_distributed_inline_size,
    resolve_normal_flow_inline_size,
};

pub(super) fn layout_flex_container(
    measurer: &dyn TextMeasurer,
    node: &mut LayoutBox<'_, '_>,
    sizing_input: SizeResolutionInput,
    inline_size: ResolvedAxisSize,
    content_box: FlowContentBox,
    forced_block_size: Option<(ResolvedAxisSize, bool)>,
) -> f32 {
    let origin = [
        content_box.inline_start.get(),
        content_box.block_start.get(),
    ];
    for child in &mut node.children {
        if child.positioning_scheme().is_absolutely_positioned() {
            child.absolute_position = Some(crate::absolute::AbsolutePosition::StaticAnchor(origin));
        }
    }

    let context = FlexFormattingContext::collect(node);
    let row = context.is_row();
    let main_axis = if row {
        SizeAxis::Inline
    } else {
        SizeAxis::Block
    };
    let mode = normal_flow_sizing_mode(node);
    let (known_block, block_definite) = if let Some((block, definite)) = forced_block_size {
        (Some(block), definite)
    } else {
        let block = definite_normal_flow_block_size(sizing_input, mode);
        (block, block.is_some())
    };
    let block_basis = known_block
        .filter(|_| block_definite)
        .map(|size| size.content().value());
    let percentage_block = block_basis.map_or(AvailableSize::Indefinite, AvailableSize::Definite);
    node.child_block_percentage_basis = percentage_block;
    let inline_basis = definite_inline_basis(inline_size.content());
    let (main_basis, cross_basis) = if row {
        (inline_basis, block_basis)
    } else {
        (block_basis, inline_basis)
    };
    let gap = resolve_gap(context.item_gap, main_basis);
    let line_gap = resolve_gap(context.line_gap, cross_basis);
    let flow = FlexFlow {
        measurer,
        context,
        content_box,
        inline_basis,
        block_basis,
    };
    let context = &flow.context;
    let entries = flow.measure_bases(node, main_axis, main_basis);
    let main_inputs: Vec<_> = entries.iter().map(|item| item.main).collect();
    let column_block = if row {
        None
    } else {
        Some(known_block.unwrap_or_else(|| {
            resolve_block_axis_size(
                sizing_input,
                mode,
                lines::natural_main_size(&main_inputs, gap).get(),
            )
        }))
    };
    let main_size = column_block.map_or(content_box.inline_size, |size| size.content().value());
    let wrap_limit = if context.wraps() {
        if row { Some(main_size) } else { main_basis }
    } else {
        None
    };
    let mut flex_lines = lines::collect_lines(&main_inputs, wrap_limit, gap);

    let measured = flow.measure_lines(node, entries, &main_inputs, &mut flex_lines, main_size, gap);

    let natural_cross = CssPx::saturating(
        (lines::gutters(line_gap, flex_lines.len())
            + flex_lines
                .iter()
                .map(|line| f64::from(line.cross_size.get()))
                .sum::<f64>()) as f32,
    );
    let block_size = column_block
        .or(known_block)
        .unwrap_or_else(|| resolve_block_axis_size(sizing_input, mode, natural_cross.get()));
    let cross_size = flow.align_lines(
        node,
        &measured,
        &mut flex_lines,
        block_size,
        natural_cross,
        line_gap,
    );

    node.flex_container_main_axis = Some(if flex_lines.len() == 1 {
        flex_lines[0].main_summary(context.main_axis(), main_size, gap)
    } else {
        FlexContainerMainAxisLayout::new(
            context.main_axis(),
            main_size,
            gap,
            SignedCssPx::saturating(
                flex_lines.iter().map(|line| line.outer_base).sum::<f64>() as f32
            ),
            SignedCssPx::saturating(
                flex_lines.iter().map(|line| line.initial_free).sum::<f64>() as f32
            ),
            FlexFreeSpaceDistribution::PerLine,
        )
    });
    node.flex_container_cross_axis = Some(FlexContainerCrossAxisLayout::new(
        if row {
            FlexCrossAxis::Block
        } else {
            FlexCrossAxis::Inline
        },
        cross_basis,
        flex_lines[0].cross_size,
        natural_cross,
        cross_size,
    ));
    node.flex_lines = flex_lines.into_boxed_slice();
    finish_resolved_size(node, inline_size, block_size)
}

struct FlexFlow<'a> {
    measurer: &'a dyn TextMeasurer,
    context: FlexFormattingContext,
    content_box: FlowContentBox,
    inline_basis: Option<CssPx>,
    block_basis: Option<CssPx>,
}

impl FlexFlow<'_> {
    fn origin(&self) -> [f32; 2] {
        [
            self.content_box.inline_start.get(),
            self.content_box.block_start.get(),
        ]
    }

    fn measure_bases(
        &self,
        node: &mut LayoutBox<'_, '_>,
        main_axis: SizeAxis,
        main_basis: Option<CssPx>,
    ) -> Vec<ItemEntry> {
        let context = &self.context;
        let row = context.is_row();
        let cross_axis = if row {
            SizeAxis::Block
        } else {
            SizeAxis::Inline
        };
        let percentage_block = node.child_block_percentage_basis;
        let mut entries = Vec::with_capacity(context.items.len());
        for item in &context.items {
            let child = &mut node.children[item.source_index];
            let constraints =
                normal_flow_child_inline_input(self.content_box, child, percentage_block)
                    .constraints;
            let input = size_resolution_input_for_layout_box(
                self.measurer,
                child,
                constraints,
                !child.is_image(),
            );
            let cross_style = input.style().axis(cross_axis).preferred();
            let can_stretch = cross_style == StylePreferredSize::Auto;
            let stretches = can_stretch && uses_stretch(item.alignment);
            let mut range = ImageRange::default();
            // A stretched item in a definite single line has a definite
            // cross size. Replaced sizing can transfer it through the ratio.
            let cross_basis = if row {
                self.block_basis
            } else {
                self.inline_basis
            };
            let stretched_cross = cross_basis
                .filter(|_| stretches && !context.wraps() && (!row || child.is_image()))
                .map(|extent| {
                    let (before, after) = axis_margins(child, cross_axis, false);
                    let target = CssPx::saturating(
                        (f64::from(extent.get()) - f64::from(before.get()) - f64::from(after.get()))
                            as f32,
                    );
                    distribute(
                        child,
                        input,
                        cross_axis,
                        content_for_border(child, input, cross_axis, target),
                        &mut range,
                    )
                });
            let column_inline = if row {
                None
            } else {
                stretched_cross.or_else(|| {
                    (!child.is_image()).then(|| {
                        let mode = if can_stretch {
                            NormalFlowSizingMode::AtomicInline
                        } else {
                            NormalFlowSizingMode::FlexItemMainAxis
                        };
                        resolve_normal_flow_inline_size(input, mode)
                    })
                })
            };
            let provisional_cross = if row { stretched_cross } else { column_inline };

            let (base, measured_base) = main_base(
                self.measurer,
                child,
                item,
                input,
                MainBasis {
                    axis: main_axis,
                    available: main_basis,
                    provisional_cross,
                },
                &mut range,
            );
            let (main_start, main_end) = axis_margins(child, main_axis, context.main_reversed());
            let edges = axis_edges(child, input, main_axis);
            let axis_input = FlexItemMainAxisInput::new(
                CssPx::saturating((f64::from(base.get()) + edges) as f32),
                main_start,
                main_end,
                item.grow,
                item.shrink,
            )
            .expect("computed flex factors are finite and nonnegative");
            let mut bounds = axis_constraints(
                input.style().axis(main_axis),
                input.constraint_space().containing_size_for_axis(main_axis),
            );
            if child.is_image() {
                let limit = CssPx::saturating(LIMIT);
                bounds = AxisSizeConstraints::new(
                    bounds
                        .min()
                        .map(|min| CssPx::saturating(min.get().min(LIMIT))),
                    Some(
                        bounds
                            .max()
                            .map_or(limit, |max| CssPx::saturating(max.get().min(LIMIT))),
                    ),
                );
            }
            let main = MainItem {
                axis_input,
                base,
                edges,
                constraints: bounds,
            };
            entries.push(ItemEntry {
                input,
                main,
                column_inline,
                can_stretch,
                range,
                measured_base,
            });
        }
        entries
    }

    fn measure_lines(
        &self,
        node: &mut LayoutBox<'_, '_>,
        mut entries: Vec<ItemEntry>,
        main_inputs: &[MainItem],
        flex_lines: &mut [lines::FlexLine],
        main_size: CssPx,
        gap: CssPx,
    ) -> Vec<MeasuredItem> {
        let context = &self.context;
        let row = context.is_row();
        let (main_axis, cross_axis, main_basis) = if row {
            (SizeAxis::Inline, SizeAxis::Block, self.inline_basis)
        } else {
            (SizeAxis::Block, SizeAxis::Inline, self.block_basis)
        };
        let origin = self.origin();
        let mut measured = Vec::with_capacity(entries.len());
        for line in flex_lines {
            let targets = line.flex(&main_inputs[line.items.clone()], main_size, gap);
            let mut main_targets = Vec::with_capacity(targets.len());
            let mut used = lines::gutters(gap, targets.len());
            for (index, target) in line.items.clone().zip(targets) {
                let entry = &mut entries[index];
                let child = &node.children[context.items[index].source_index];
                let target = distribute(child, entry.input, main_axis, target, &mut entry.range);
                used += f64::from(target.border().get())
                    + f64::from(entry.main.axis_input.margin_start().get())
                    + f64::from(entry.main.axis_input.margin_end().get());
                main_targets.push(target);
            }
            line.remaining = f64::from(main_size.get()) - used;
            let (mut cursor, spacing) = lines::packing(
                context.justify,
                line.remaining,
                line.items.len(),
                context.main_reversed(),
                row,
            );
            for (index, main_target) in line.items.clone().zip(main_targets) {
                let entry = &entries[index];
                let item = &context.items[index];
                let child = &mut node.children[item.source_index];
                cursor += f64::from(entry.main.axis_input.margin_start().get());
                let main_offset = SignedCssPx::saturating(lines::physical_offset(
                    cursor,
                    main_target.border(),
                    main_size,
                    context.main_reversed(),
                ) as f32);
                cursor += f64::from(main_target.border().get())
                    + f64::from(entry.main.axis_input.margin_end().get())
                    + f64::from(gap.get())
                    + spacing;

                let forced = ForcedAxisSizes {
                    inline: if row {
                        Some(main_target)
                    } else {
                        entry.column_inline
                    },
                    block: (!row).then_some(main_target),
                    block_definite: !row
                        && (main_basis.is_some()
                            || length_basis(&item.basis, main_basis).is_some()
                            || (item.basis == FlexBasis::Auto
                                && matches!(
                                    entry.input.style().block().preferred(),
                                    StylePreferredSize::Length(_)
                                ))),
                    image_range: entry.range,
                    ..ForcedAxisSizes::default()
                };
                let point = project(origin, row, main_offset.get().into(), 0.0);
                let reuse = entry.measured_base
                    && crate::table::grid_for_wrapper(child).is_none()
                    && !forced.block_definite
                    && child
                        .used_content_size
                        .is_some_and(|used| used.block().value() == main_target.content().value());
                if reuse {
                    child.shift_flow_subtree([point[0] - child.rect.x, point[1] - child.rect.y]);
                    child.used_content_size = child.used_content_size.map(|size| {
                        crate::UsedContentSize::new(size.inline(), main_target.content())
                    });
                } else {
                    layout_box(
                        self.measurer,
                        child,
                        point[0],
                        point[1],
                        entry.input.constraint_space(),
                        BoxSizing::Flow(forced),
                        None,
                    );
                }

                let hypothetical = CssPx::saturating(if row {
                    child.rect.height
                } else {
                    child.rect.width
                });
                let (before, after) = axis_margins(child, cross_axis, context.cross_reversed());
                let alignment = cross_alignment(item.alignment, context.cross_reversed(), !row);
                let cross = FlexItemCrossAxisInput::new(
                    hypothetical,
                    before,
                    after,
                    alignment,
                    entry.can_stretch,
                );
                line.cross_size =
                    CssPx::saturating(line.cross_size.get().max(cross.outer_hypothetical_size()));
                measured.push(MeasuredItem {
                    main: FlexItemMainAxisLayout::new(
                        entry.main.axis_input,
                        main_target.border(),
                        main_offset,
                    ),
                    cross,
                    forced,
                    input: entry.input,
                });
            }
        }
        measured
    }

    fn align_lines(
        &self,
        node: &mut LayoutBox<'_, '_>,
        measured: &[MeasuredItem],
        flex_lines: &mut [lines::FlexLine],
        block_size: ResolvedAxisSize,
        natural_cross: CssPx,
        line_gap: CssPx,
    ) -> CssPx {
        let context = &self.context;
        let row = context.is_row();
        let cross_size = if row {
            block_size.content().value()
        } else {
            self.content_box.inline_size
        };
        let origin = self.origin();
        let free_cross = f64::from(cross_size.get()) - f64::from(natural_cross.get());
        let (mut line_cursor, line_spacing) = if context.wraps() {
            lines::packing(
                context.align_content,
                free_cross,
                flex_lines.len(),
                context.cross_reversed(),
                !row,
            )
        } else {
            (0.0, 0.0)
        };
        let stretch_lines = context.wraps()
            && matches!(
                context.align_content,
                ContentAlignment::Normal
                    | ContentAlignment::Distribution(AlignmentDistribution::Stretch)
            );
        let stretch_per_line = if stretch_lines {
            free_cross.max(0.0) / flex_lines.len() as f64
        } else {
            0.0
        };

        for line in flex_lines {
            line.cross_size = if context.wraps() {
                CssPx::saturating((f64::from(line.cross_size.get()) + stretch_per_line) as f32)
            } else {
                cross_size
            };
            line.cross_offset = SignedCssPx::saturating(lines::physical_offset(
                line_cursor,
                line.cross_size,
                cross_size,
                context.cross_reversed(),
            ) as f32);
            for index in line.items.clone() {
                let item = &context.items[index];
                let child = &mut node.children[item.source_index];
                let measured = &measured[index];
                let cross = measured.cross;
                let mut forced = measured.forced;
                let mut final_cross = cross.hypothetical_cross_size();
                if cross.can_stretch() && uses_stretch(item.alignment) {
                    let target = CssPx::saturating(
                        line.cross_size.get()
                            - cross.margin_before().get()
                            - cross.margin_after().get(),
                    );
                    final_cross = if row {
                        let block = stretch_row_item(
                            child,
                            measured.input,
                            cross,
                            target,
                            block_size.content(),
                            line.cross_size,
                            &mut forced.image_range,
                        );
                        forced.block = Some(block);
                        // Preserve the engine's existing automatic row height basis.
                        forced.block_definite = self.block_basis.is_some();
                        block.border()
                    } else {
                        if let Some(image) = child.image_sizing {
                            forced.image_range.include(image.range);
                        }
                        let inline = if let Some(inline) = measured
                            .forced
                            .inline
                            .filter(|inline| inline.border() == target)
                        {
                            inline
                        } else {
                            distribute(
                                child,
                                measured.input,
                                SizeAxis::Inline,
                                content_for_border(child, measured.input, SizeAxis::Inline, target),
                                &mut forced.image_range,
                            )
                        };
                        forced.inline = Some(inline);
                        inline.border()
                    };
                }

                let free = f64::from(line.cross_size.get())
                    - f64::from(final_cross.get())
                    - f64::from(cross.margin_before().get())
                    - f64::from(cross.margin_after().get());
                let inset = f64::from(cross.margin_before().get())
                    + cross_inset(item.alignment, free, context.cross_reversed(), !row);
                let offset = f64::from(line.cross_offset.get())
                    + lines::physical_offset(
                        inset,
                        final_cross,
                        line.cross_size,
                        context.cross_reversed(),
                    );
                let cross_offset = SignedCssPx::saturating(offset as f32);
                let point = project(
                    origin,
                    row,
                    measured.main.main_offset().get().into(),
                    offset,
                );

                let table = crate::table::grid_for_wrapper(child).is_some();
                let same_row_height =
                    row && !child.is_image()
                        && !table
                        && !forced.block_definite
                        && forced.block.zip(child.used_content_size).is_some_and(
                            |(block, used)| block.content().value() == used.block().value(),
                        );
                if forced == measured.forced || same_row_height {
                    child.shift_flow_subtree([point[0] - child.rect.x, point[1] - child.rect.y]);
                    if !table && let Some((block, used)) = forced.block.zip(child.used_content_size)
                    {
                        child.used_content_size =
                            Some(crate::UsedContentSize::new(used.inline(), block.content()));
                    }
                } else {
                    layout_box(
                        self.measurer,
                        child,
                        point[0],
                        point[1],
                        measured.input.constraint_space(),
                        BoxSizing::Flow(forced),
                        None,
                    );
                }
                child.flex_item_main_axis = Some(measured.main);
                child.flex_item_cross_axis = Some(FlexItemCrossAxisLayout::new(
                    cross,
                    final_cross,
                    cross_offset,
                ));
            }
            line_cursor +=
                f64::from(line.cross_size.get()) + f64::from(line_gap.get()) + line_spacing;
        }
        cross_size
    }
}

struct ItemEntry {
    input: SizeResolutionInput,
    main: MainItem,
    column_inline: Option<ResolvedAxisSize>,
    can_stretch: bool,
    range: ImageRange,
    measured_base: bool,
}

struct MeasuredItem {
    input: SizeResolutionInput,
    main: FlexItemMainAxisLayout,
    cross: FlexItemCrossAxisInput,
    forced: ForcedAxisSizes,
}

struct MainBasis {
    axis: SizeAxis,
    available: Option<CssPx>,
    provisional_cross: Option<ResolvedAxisSize>,
}

fn main_base(
    measurer: &dyn TextMeasurer,
    child: &mut LayoutBox<'_, '_>,
    item: &FlexItem,
    input: SizeResolutionInput,
    basis: MainBasis,
    range: &mut ImageRange,
) -> (CssPx, bool) {
    let MainBasis {
        axis,
        available,
        provisional_cross,
    } = basis;
    if let Some(length) = length_basis(&item.basis, available) {
        let length = if child.is_image() {
            range
                .component(length.get().into())
                .expect("finite flex basis")
        } else {
            length
        };
        return (length, false);
    }

    let uses_preferred = item.basis == FlexBasis::Auto;
    if child.is_image() {
        let image = flex_image_basis(
            child,
            input.constraint_space(),
            axis,
            uses_preferred,
            provisional_cross,
        );
        range.include(image.range);
        let main = match axis {
            SizeAxis::Inline => image.inline,
            SizeAxis::Block => image.block,
        };
        return (main.content().preferred_value(), false);
    }

    let preferred = input.style().axis(axis).preferred();
    let table_block = axis == SizeAxis::Block && crate::table::grid_for_wrapper(child).is_some();
    if uses_preferred && !table_block {
        match preferred {
            StylePreferredSize::Length(length) => return (length, false),
            StylePreferredSize::Percentage(percentage) => {
                if let Some(size) = percentage
                    .resolve_against(input.constraint_space().containing_size_for_axis(axis))
                {
                    return (size, false);
                }
            }
            StylePreferredSize::Auto => {}
        }
    }

    if axis == SizeAxis::Inline {
        let intrinsic = input.intrinsic();
        let base = match item.basis {
            FlexBasis::Intrinsic(IntrinsicSizeKeyword::MinContent) => {
                intrinsic.min_content_inline_size()
            }
            FlexBasis::Intrinsic(IntrinsicSizeKeyword::FitContent) => {
                crate::resolve_shrink_to_fit_inline_size(
                    crate::ShrinkToFitInput::from_intrinsic_sizes(
                        intrinsic,
                        input.constraint_space().available_size_after_edges(
                            SizeAxis::Inline,
                            input.style().box_metrics().inline_edges(),
                            CssPx::ZERO,
                        ),
                    ),
                )
                .value()
            }
            _ => intrinsic.max_content_inline_size(),
        };
        return (base, false);
    }

    // The automatic block contribution needs actual normal-flow measurement
    // at a provisional cross width, including any text wrapping.
    let forced = ForcedAxisSizes {
        inline: provisional_cross,
        measure_auto_block: !uses_preferred,
        ..ForcedAxisSizes::default()
    };
    layout_box(
        measurer,
        child,
        0.0,
        0.0,
        input.constraint_space(),
        BoxSizing::Flow(forced),
        None,
    );
    let base = if table_block {
        // The measured wrapper contains grid edges and captions. The flex
        // main size adds grid edges after this content-based measurement.
        content_for_border(child, input, axis, CssPx::saturating(child.rect.height))
    } else {
        child
            .used_content_size
            .map_or(CssPx::ZERO, |size| size.block().preferred_value())
    };
    (base, true)
}

fn distribute(
    child: &LayoutBox<'_, '_>,
    input: SizeResolutionInput,
    axis: SizeAxis,
    content: CssPx,
    range: &mut ImageRange,
) -> ResolvedAxisSize {
    let content = if child.is_image() {
        range
            .component(content.get().into())
            .expect("finite flex target")
    } else {
        content
    };
    let size = match axis {
        SizeAxis::Inline => resolve_flex_distributed_inline_size(input, content),
        SizeAxis::Block => resolve_flex_distributed_block_size(input, content),
    };
    if child.is_image() {
        ResolvedAxisSize::for_image(size.content(), axis_edges(child, input, axis))
    } else {
        size
    }
}

fn axis_edges(child: &LayoutBox<'_, '_>, input: SizeResolutionInput, axis: SizeAxis) -> f64 {
    let metrics = input.style().box_metrics();
    match (axis, child.is_image()) {
        (SizeAxis::Inline, true) => metrics.image_inline_edges(),
        (SizeAxis::Block, true) => metrics.image_block_edges(),
        (SizeAxis::Inline, false) => f64::from(metrics.inline_edges().get()),
        (SizeAxis::Block, false) => f64::from(metrics.block_edges().get()),
    }
}

fn content_for_border(
    child: &LayoutBox<'_, '_>,
    input: SizeResolutionInput,
    axis: SizeAxis,
    border: CssPx,
) -> CssPx {
    CssPx::saturating((f64::from(border.get()) - axis_edges(child, input, axis)) as f32)
}

fn axis_margins(
    child: &LayoutBox<'_, '_>,
    axis: SizeAxis,
    reversed: bool,
) -> (SignedCssPx, SignedCssPx) {
    let margins = child.flow_margins();
    let (start, end) = match axis {
        SizeAxis::Inline => (margins.inline_start(), margins.inline_end()),
        SizeAxis::Block => (margins.block_start(), margins.block_end()),
    };
    if reversed { (end, start) } else { (start, end) }
}

fn uses_stretch(alignment: ItemAlignment) -> bool {
    matches!(
        alignment,
        ItemAlignment::Normal | ItemAlignment::Stretch | ItemAlignment::Auto
    )
}

fn cross_alignment(
    alignment: ItemAlignment,
    reversed: bool,
    inline: bool,
) -> FlexCrossAxisAlignment {
    match alignment {
        ItemAlignment::Position(_, position) => {
            lines::positional_alignment(position, reversed, inline)
        }
        ItemAlignment::Baseline(baseline) => {
            lines::positional_alignment(lines::baseline_fallback(baseline), reversed, inline)
        }
        _ => FlexCrossAxisAlignment::Stretch,
    }
}

fn cross_inset(alignment: ItemAlignment, free: f64, reversed: bool, inline: bool) -> f64 {
    match alignment {
        ItemAlignment::Position(overflow, position) => {
            lines::positional_offset(position, overflow, free, reversed, inline)
        }
        ItemAlignment::Baseline(baseline) => lines::positional_offset(
            lines::baseline_fallback(baseline),
            Some(OverflowAlignment::Safe),
            free,
            reversed,
            inline,
        ),
        _ => 0.0,
    }
}

fn project(origin: [f32; 2], row: bool, main: f64, cross: f64) -> [f32; 2] {
    let [x, y] = if row { [main, cross] } else { [cross, main] };
    [
        SignedCssPx::saturating((f64::from(origin[0]) + x) as f32).get(),
        SignedCssPx::saturating((f64::from(origin[1]) + y) as f32).get(),
    ]
}

/// Preserve the replaced sizing pipeline's exact content height and range
/// evidence when a naturally sized row leaves an image or wrapper unchanged.
fn stretch_row_item(
    child: &LayoutBox<'_, '_>,
    input: SizeResolutionInput,
    cross: FlexItemCrossAxisInput,
    mut target: CssPx,
    container_block: UsedAxisSize,
    line_size: CssPx,
    range: &mut ImageRange,
) -> ResolvedAxisSize {
    let natural_row = child.contains_image && container_block.is_natural_block_size();
    if natural_row
        && (cross.outer_hypothetical_size() == line_size.get()
            || target < cross.hypothetical_cross_size())
    {
        target = cross.hypothetical_cross_size();
    }

    let metrics = input.style().box_metrics();
    let content = if let Some(image) = child.image_sizing {
        range.include(image.range);
        image_flex_content(image.block, target, metrics.image_block_edges(), range)
    } else if child.contains_image {
        let measured = child.used_content_size.map(|size| size.block().value());
        let content =
            CssPx::saturating((f64::from(target.get()) - metrics.image_block_edges()) as f32);
        if natural_row
            && let Some(height) = measured
            && (target == cross.hypothetical_cross_size() || content < height)
        {
            height
        } else {
            content
        }
    } else {
        content_for_border(child, input, SizeAxis::Block, target)
    };
    let size = distribute(child, input, SizeAxis::Block, content, range);
    if natural_row
        && !child.is_image()
        && child
            .used_content_size
            .is_some_and(|measured| size.content().value() >= measured.block().value())
    {
        size.with_natural_stretch()
    } else {
        size
    }
}
