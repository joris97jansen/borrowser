use css::{Length, LengthPercentage};

use crate::float::matches_clear;
use crate::{
    BlockFormattingParticipation, CollapsedMargin, DisplayBoxBehavior, FlexFormattingParticipation,
    FloatSide, FlowParticipation, LayoutBox, MarginCollapseCase,
};

/// Prepare adjoining groups before sizing. A float's geometry may depend on
/// the same margins being prepared, so only its side is known in this pass.
pub(crate) fn prepare_block_margins(root: &mut LayoutBox<'_, '_>) {
    prepare_groups(root, &mut [false; 2]);
}

fn prepare_groups(node: &mut LayoutBox<'_, '_>, preceding_floats: &mut [bool; 2]) {
    if node.positioning_deferred {
        return;
    }

    let may_clear = is_in_flow_block(node)
        && [FloatSide::Left, FloatSide::Right]
            .into_iter()
            .zip(*preceding_floats)
            .any(|(side, present)| present && matches_clear(node.clear_value(), side));

    let mut local_floats = [false; 2];
    let child_floats = if node.establishes_float_context() || !is_in_flow_block(node) {
        &mut local_floats
    } else {
        &mut *preceding_floats
    };
    for child in &mut node.children {
        prepare_groups(child, child_floats);
    }

    match node.flow_participation() {
        FlowParticipation::Float(FloatSide::Left) => preceding_floats[0] = true,
        FlowParticipation::Float(FloatSide::Right) => preceding_floats[1] = true,
        _ => {}
    }
    node.block_margin_collapse = BlockMarginCollapse::for_box(node, may_clear);
}

/// Adjoining block margins determined from the generated box tree before
/// placement. Keep both signs until the entire group has been assembled.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct BlockMarginCollapse {
    pub(crate) start: CollapsedMargin,
    pub(crate) end: CollapsedMargin,
    pub(crate) joins_first_child: bool,
    pub(crate) joins_last_child: bool,
    /// When both edges adjoin, end holds the whole group. Start still gives
    /// this box's hypothetical border position with a separating bottom edge.
    pub(crate) through: bool,
    /// Parent groups stop at children that can acquire clearance. Actual
    /// sibling collapse and clearance are decided from placed float areas.
    may_clear: bool,
}

impl BlockMarginCollapse {
    fn for_box(node: &LayoutBox<'_, '_>, may_clear: bool) -> Self {
        if !is_in_flow_block(node) {
            return Self::default();
        }

        let margins = node.flow_margins();
        let mut result = Self {
            start: CollapsedMargin::single(margins.block_start()),
            end: CollapsedMargin::single(margins.block_end()),
            may_clear,
            ..Self::default()
        };
        if !matches!(
            node.display_behavior(),
            DisplayBoxBehavior::Block | DisplayBoxBehavior::ListItem
        ) || node.establishes_formatting_context().is_some()
            || node.flex_formatting_participation() == FlexFormattingParticipation::FlexItem
            || node.replaced.is_some()
            || node.replaced_presentation().is_some()
            || node.list_marker.is_some()
        {
            return result;
        }

        let metrics = node.box_metrics();
        let start_open = metrics.border_top == 0.0 && metrics.padding_top == 0.0;
        let end_open = metrics.border_bottom == 0.0 && metrics.padding_bottom == 0.0;
        let height = node.style.height();
        let children = node
            .children
            .iter()
            .filter(|child| child.flow_participation().contributes_to_parent_flow());
        let first = children.clone().next();
        let last = children.clone().next_back();
        result.joins_first_child = start_open
            && first.is_some_and(|child| {
                is_in_flow_block(child) && !child.block_margin_collapse.may_clear
            });
        let groups = children.map(|child| child.block_margin_collapse);
        result.joins_last_child = end_open
            && height.is_none()
            && last.is_some_and(is_in_flow_block)
            && !groups
                .clone()
                .rev()
                .take_while(|margins| margins.through)
                .any(|margins| margins.may_clear);
        result.through = start_open
            && end_open
            && matches!(
                height,
                None | Some(LengthPercentage::Length(Length::Px(0.0)))
            )
            && groups
                .clone()
                .all(|margins| margins.through && !margins.may_clear);

        if result.joins_first_child {
            result.start = adjoining_child_margins(
                result.start,
                groups.clone().take_while(|margins| !margins.may_clear),
                true,
            );
        }
        if result.through {
            result.end = result.end.adjoin(result.start);
        } else if result.joins_last_child {
            result.end = adjoining_child_margins(result.end, groups.rev(), false);
        }
        result
    }

    pub(crate) fn debug_suffix(self) -> String {
        let mut suffix = String::new();
        for (adjoins, case, group) in [
            (
                self.joins_first_child,
                MarginCollapseCase::ParentBlockStartWithFirstInFlowChild,
                self.start,
            ),
            (
                self.joins_last_child,
                MarginCollapseCase::ParentBlockEndWithLastInFlowChild,
                self.end,
            ),
            (
                self.through,
                MarginCollapseCase::EmptyBlockSelfCollapse,
                self.end,
            ),
        ] {
            if adjoins {
                use std::fmt::Write as _;
                write!(
                    suffix,
                    " margin-group=(case={} {})",
                    case.as_debug_label(),
                    group.as_debug_label()
                )
                .expect("write snapshot");
            }
        }
        suffix
    }
}

fn adjoining_child_margins(
    mut group: CollapsedMargin,
    children: impl Iterator<Item = BlockMarginCollapse>,
    from_start: bool,
) -> CollapsedMargin {
    for margins in children {
        // For a through child either edge belongs to the whole end group.
        let adjoining = if from_start && !margins.through {
            margins.start
        } else {
            margins.end
        };
        group = group.adjoin(adjoining);
        if !margins.through {
            break;
        }
    }
    group
}

pub(crate) fn is_in_flow_block(node: &LayoutBox<'_, '_>) -> bool {
    node.block_formatting_participation() == BlockFormattingParticipation::BlockLevel
        && node.flow_participation().contributes_to_parent_flow()
}
