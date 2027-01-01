//! Formatting-context and flow participation classification.

use crate::{BoxKind, FlowParticipation, OverflowPolicy};
use css::StyledNode;

use super::display::{DisplayBoxBehavior, PrincipalBox};
use super::table::TableBoxKind;

/// Formatting-context kinds modeled by the current layout subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormattingContextKind {
    /// An independent normal-flow block formatting scope.
    Block,
    /// An independent flex formatting scope.
    Flex,
    /// An independent grid formatting scope.
    Grid,
    /// A table grid and its internal boxes.
    Table,
    /// A block container whose flow is laid out in column fragmentainers.
    MultiColumn,
}

/// How a generated box participates in the current block-flow model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockFormattingParticipation {
    /// The document/root generated box that seeds the initial block context.
    Root,
    /// A generated block-level role. Flow participation governs placement.
    BlockLevel,
    /// Inline-level content participating inside a block container's inline flow.
    InlineLevel,
    /// A generated atomic inline-level role.
    AtomicInline,
    /// Reserved for generated boxes that are not current block-flow participants.
    None,
}

/// How a generated box participates in the current inline-flow model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineFormattingParticipation {
    /// The box is not an inline formatting participant.
    None,
    /// Inline container whose descendants participate in the same context.
    InlineContainer,
    /// Text run contributing inline text fragments.
    TextRun,
    /// Atomic inline-level box represented as one line-building token.
    AtomicInline,
}

/// How a generated box participates in a flex formatting context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlexFormattingParticipation {
    /// The box is not a flex item.
    None,
    /// Direct generated in-flow child of a flex container.
    FlexItem,
}

pub(super) fn principal_establishes_containing_block(
    principal: PrincipalBox,
    flex_participation: FlexFormattingParticipation,
) -> bool {
    match principal.behavior() {
        DisplayBoxBehavior::Inline => {
            // Inline flex items and out-of-flow inline elements are block
            // containers for their descendants. Placement keeps its own scope.
            flex_participation == FlexFormattingParticipation::FlexItem
                || principal
                    .positioning_scheme()
                    .flow_participation()
                    .out_of_flow_kind()
                    .is_some()
        }
        DisplayBoxBehavior::DocumentRoot
        | DisplayBoxBehavior::DocumentElement
        | DisplayBoxBehavior::Block
        | DisplayBoxBehavior::FlexContainer
        | DisplayBoxBehavior::GridContainer
        | DisplayBoxBehavior::InlineBlock
        | DisplayBoxBehavior::ListItem
        | DisplayBoxBehavior::Anonymous
        | DisplayBoxBehavior::Table(_) => true,
        DisplayBoxBehavior::TextRun
        | DisplayBoxBehavior::ReplacedInline
        | DisplayBoxBehavior::Marker => false,
    }
}

pub(super) fn principal_establishes_formatting_context(
    principal: PrincipalBox,
    styled: &StyledNode<'_>,
    is_layout_root: bool,
) -> Option<FormattingContextKind> {
    match principal.behavior() {
        DisplayBoxBehavior::FlexContainer => Some(FormattingContextKind::Flex),
        DisplayBoxBehavior::GridContainer => Some(FormattingContextKind::Grid),
        DisplayBoxBehavior::Table(part) => table_formatting_context(part),
        DisplayBoxBehavior::Block
        | DisplayBoxBehavior::ListItem
        | DisplayBoxBehavior::DocumentElement
            if principal.replaced_kind().is_none()
                && crate::multicol::ColumnRequest::from_style(&styled.style).is_some() =>
        {
            Some(FormattingContextKind::MultiColumn)
        }
        DisplayBoxBehavior::DocumentRoot
        | DisplayBoxBehavior::DocumentElement
        | DisplayBoxBehavior::InlineBlock => Some(FormattingContextKind::Block),
        DisplayBoxBehavior::Block | DisplayBoxBehavior::ListItem
            if is_layout_root
                || principal.positioning_scheme().is_absolutely_positioned()
                || matches!(principal.flow_participation(), FlowParticipation::Float(_))
                || overflow_establishes_formatting_context(styled) =>
        {
            Some(FormattingContextKind::Block)
        }
        DisplayBoxBehavior::Block
        | DisplayBoxBehavior::ListItem
        | DisplayBoxBehavior::Anonymous
        | DisplayBoxBehavior::Inline
        | DisplayBoxBehavior::TextRun
        | DisplayBoxBehavior::ReplacedInline
        | DisplayBoxBehavior::Marker => None,
    }
}

pub(super) fn table_formatting_context(part: TableBoxKind) -> Option<FormattingContextKind> {
    match part {
        TableBoxKind::Grid => Some(FormattingContextKind::Table),
        TableBoxKind::Wrapper | TableBoxKind::Caption | TableBoxKind::Cell => {
            Some(FormattingContextKind::Block)
        }
        _ => None,
    }
}

fn overflow_establishes_formatting_context(styled: &StyledNode<'_>) -> bool {
    OverflowPolicy::from_css_overflow(styled.style.overflow())
        .establishes_independent_formatting_context()
}

pub(super) fn principal_block_formatting_participation(
    principal: PrincipalBox,
) -> BlockFormattingParticipation {
    if principal.kind() == BoxKind::InlineBlock {
        return BlockFormattingParticipation::AtomicInline;
    }
    match principal.behavior() {
        DisplayBoxBehavior::DocumentRoot => BlockFormattingParticipation::Root,
        DisplayBoxBehavior::DocumentElement
        | DisplayBoxBehavior::Block
        | DisplayBoxBehavior::FlexContainer
        | DisplayBoxBehavior::GridContainer
        | DisplayBoxBehavior::ListItem
        | DisplayBoxBehavior::Anonymous
        | DisplayBoxBehavior::Table(_) => BlockFormattingParticipation::BlockLevel,
        DisplayBoxBehavior::Inline | DisplayBoxBehavior::TextRun => {
            BlockFormattingParticipation::InlineLevel
        }
        DisplayBoxBehavior::InlineBlock | DisplayBoxBehavior::ReplacedInline => {
            BlockFormattingParticipation::AtomicInline
        }
        DisplayBoxBehavior::Marker => BlockFormattingParticipation::None,
    }
}

pub(super) fn principal_inline_formatting_participation(
    principal: PrincipalBox,
) -> InlineFormattingParticipation {
    if principal.kind() == BoxKind::InlineBlock {
        return InlineFormattingParticipation::AtomicInline;
    }
    match principal.behavior() {
        DisplayBoxBehavior::Inline => InlineFormattingParticipation::InlineContainer,
        DisplayBoxBehavior::TextRun => InlineFormattingParticipation::TextRun,
        DisplayBoxBehavior::InlineBlock | DisplayBoxBehavior::ReplacedInline => {
            InlineFormattingParticipation::AtomicInline
        }
        DisplayBoxBehavior::DocumentRoot
        | DisplayBoxBehavior::DocumentElement
        | DisplayBoxBehavior::Block
        | DisplayBoxBehavior::FlexContainer
        | DisplayBoxBehavior::GridContainer
        | DisplayBoxBehavior::ListItem
        | DisplayBoxBehavior::Anonymous
        | DisplayBoxBehavior::Table(_)
        | DisplayBoxBehavior::Marker => InlineFormattingParticipation::None,
    }
}
