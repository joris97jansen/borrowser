use css::{Length, LengthPercentage};

use crate::{
    BlockFormattingParticipation, CollapsedMargin, DisplayBoxBehavior, FlexFormattingParticipation,
    LayoutBox, MarginCollapseCase,
};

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
}

impl BlockMarginCollapse {
    pub(crate) fn for_box(node: &LayoutBox<'_, '_>) -> Self {
        if !is_in_flow_block(node) || node.positioning_deferred {
            return Self::default();
        }

        let margins = node.flow_margins();
        let mut result = Self {
            start: CollapsedMargin::single(margins.block_start()),
            end: CollapsedMargin::single(margins.block_end()),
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
        result.joins_first_child = start_open && first.is_some_and(is_in_flow_block);
        result.joins_last_child =
            end_open && height.is_none() && last.is_some_and(is_in_flow_block);
        let groups = children.map(|child| child.block_margin_collapse);
        result.through = start_open
            && end_open
            && matches!(
                height,
                None | Some(LengthPercentage::Length(Length::Px(0.0)))
            )
            && groups.clone().all(|margins| margins.through);

        if result.joins_first_child {
            result.start = adjoining_child_margins(result.start, groups.clone(), true);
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
