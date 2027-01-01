//! CSS table roles and anonymous box fix-up before geometry.

use std::rc::Rc;

use css::{Display, StyledNode};
use html::Node;

use crate::{BoxKind, text::is_html_ascii_whitespace};

use super::display::{BoxGenerationRole, DisplayBoxBehavior, ParentFlow, PrincipalBox};

/// A role in the generated table formatting tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableBoxKind {
    Wrapper,
    Grid,
    Caption,
    RowGroup,
    HeaderGroup,
    FooterGroup,
    Row,
    ColumnGroup,
    Column,
    Cell,
}

impl TableBoxKind {
    pub(super) fn from_display(display: Display) -> Option<Self> {
        Some(match display {
            Display::Table | Display::InlineTable => Self::Wrapper,
            Display::TableCaption => Self::Caption,
            Display::TableRowGroup => Self::RowGroup,
            Display::TableHeaderGroup => Self::HeaderGroup,
            Display::TableFooterGroup => Self::FooterGroup,
            Display::TableRow => Self::Row,
            Display::TableColumnGroup => Self::ColumnGroup,
            Display::TableColumn => Self::Column,
            Display::TableCell => Self::Cell,
            _ => return None,
        })
    }

    pub(super) fn display(self, outer_kind: BoxKind) -> Display {
        match self {
            Self::Wrapper if outer_kind == BoxKind::InlineBlock => Display::InlineTable,
            Self::Wrapper | Self::Grid => Display::Table,
            Self::Caption => Display::TableCaption,
            Self::RowGroup => Display::TableRowGroup,
            Self::HeaderGroup => Display::TableHeaderGroup,
            Self::FooterGroup => Display::TableFooterGroup,
            Self::Row => Display::TableRow,
            Self::ColumnGroup => Display::TableColumnGroup,
            Self::Column => Display::TableColumn,
            Self::Cell => Display::TableCell,
        }
    }

    pub(crate) fn as_debug_label(self) -> &'static str {
        match self {
            Self::Wrapper => "table-wrapper",
            Self::Grid => "table-grid",
            Self::Caption => "table-caption",
            Self::RowGroup => "table-row-group",
            Self::HeaderGroup => "table-header-group",
            Self::FooterGroup => "table-footer-group",
            Self::Row => "table-row",
            Self::ColumnGroup => "table-column-group",
            Self::Column => "table-column",
            Self::Cell => "table-cell",
        }
    }

    fn is_non_root(self) -> bool {
        !matches!(self, Self::Wrapper | Self::Grid)
    }

    fn is_proper_grid_child(self) -> bool {
        self.is_non_root() && self != Self::Cell
    }

    fn is_proper_descendant(self, parent: Self) -> bool {
        match parent {
            Self::Grid => self.is_non_root(),
            Self::RowGroup | Self::HeaderGroup | Self::FooterGroup => {
                matches!(self, Self::Row | Self::Cell)
            }
            Self::Row => self == Self::Cell,
            _ => false,
        }
    }
}

#[derive(Clone)]
pub(super) enum GeneratedChild<'style_tree, 'dom> {
    Styled(&'style_tree StyledNode<'dom>, PrincipalBox),
    Anonymous(TableBoxKind, BoxKind, Rc<[Self]>),
}

impl GeneratedChild<'_, '_> {
    pub(super) fn part(&self) -> Option<TableBoxKind> {
        match self {
            Self::Styled(_, principal) => match principal.behavior() {
                DisplayBoxBehavior::Table(part) => Some(part),
                _ => None,
            },
            Self::Anonymous(part, _, _) => Some(*part),
        }
    }

    pub(super) fn parent_flow(&self) -> ParentFlow {
        match self {
            Self::Styled(_, principal) => principal.parent_flow(),
            Self::Anonymous(_, BoxKind::InlineBlock, _) => ParentFlow::Inline,
            Self::Anonymous(..) => ParentFlow::Block,
        }
    }

    pub(super) fn text_source(&self) -> Option<&Node> {
        match self {
            Self::Styled(styled, principal) if principal.role() == BoxGenerationRole::TextRun => {
                Some(styled.node)
            }
            _ => None,
        }
    }

    pub(super) fn needs_table_parent(&self) -> bool {
        self.part().is_some_and(TableBoxKind::is_non_root)
    }
}

/// Repair one sibling list. Newly generated parents are repaired when the builder
/// visits them. In particular a misparented internal under a row can become a
/// nested table in the anonymous cell that contains it.
pub(super) fn fix_table_children<'style_tree, 'dom>(
    parent: Option<TableBoxKind>,
    inline_parent: bool,
    children: impl Iterator<Item = GeneratedChild<'style_tree, 'dom>>,
) -> Vec<GeneratedChild<'style_tree, 'dom>> {
    use TableBoxKind as Part;

    if parent == Some(Part::Column) {
        return Vec::new();
    }
    if parent == Some(Part::ColumnGroup) {
        return children
            .filter(|child| child.part() == Some(Part::Column))
            .collect();
    }

    let children = remove_inter_table_whitespace(parent, children);
    match parent {
        Some(Part::Grid) => wrap_runs(children, Part::Row, BoxKind::Block, |child| {
            !child.part().is_some_and(Part::is_proper_grid_child)
        }),
        Some(Part::RowGroup | Part::HeaderGroup | Part::FooterGroup) => {
            wrap_runs(children, Part::Row, BoxKind::Block, |child| {
                child.part() != Some(Part::Row)
            })
        }
        Some(Part::Row) => wrap_runs(children, Part::Cell, BoxKind::Block, |child| {
            child.part() != Some(Part::Cell)
        }),
        _ => {
            let rows = wrap_runs(children, Part::Row, BoxKind::Block, |child| {
                child.part() == Some(Part::Cell)
            });
            let outer_kind = if inline_parent {
                BoxKind::InlineBlock
            } else {
                BoxKind::Block
            };
            wrap_runs(
                rows,
                Part::Wrapper,
                outer_kind,
                GeneratedChild::needs_table_parent,
            )
        }
    }
}

fn remove_inter_table_whitespace<'style_tree, 'dom>(
    parent: Option<TableBoxKind>,
    children: impl Iterator<Item = GeneratedChild<'style_tree, 'dom>>,
) -> Vec<GeneratedChild<'style_tree, 'dom>> {
    use TableBoxKind as Part;

    let tabular_parent = parent.filter(|part| {
        matches!(
            part,
            Part::Grid | Part::RowGroup | Part::HeaderGroup | Part::FooterGroup | Part::Row
        )
    });
    let mut result = Vec::new();
    let mut previous = None;
    let mut children = children.peekable();
    while let Some(child) = children.next() {
        let is_whitespace = |child: &GeneratedChild<'_, '_>| {
            matches!(child.text_source(), Some(Node::Text { text, .. }) if
                text.chars().all(is_html_ascii_whitespace))
        };
        if !is_whitespace(&child) {
            previous = Some(child.part());
            result.push(child);
            continue;
        }

        let start = result.len();
        result.push(child);
        while let Some(whitespace) = children.next_if(is_whitespace) {
            result.push(whitespace);
        }
        let following = children.peek().map(GeneratedChild::part);
        let neighbors = [previous, following];
        let between_table_parts = neighbors
            .iter()
            .all(|side| side.flatten().is_some_and(Part::is_non_root));
        let within_table_parts = tabular_parent.is_some_and(|parent| {
            neighbors
                .into_iter()
                .flatten()
                .all(|side| side.is_some_and(|part| part.is_proper_descendant(parent)))
        });
        if between_table_parts || within_table_parts {
            result.truncate(start);
        }
    }
    result
}

fn wrap_runs<'style_tree, 'dom>(
    children: Vec<GeneratedChild<'style_tree, 'dom>>,
    part: TableBoxKind,
    outer_kind: BoxKind,
    should_wrap: impl Fn(&GeneratedChild<'style_tree, 'dom>) -> bool,
) -> Vec<GeneratedChild<'style_tree, 'dom>> {
    let mut result = Vec::new();
    let mut children = children.into_iter().peekable();
    while let Some(child) = children.next() {
        if should_wrap(&child) {
            let mut run = vec![child];
            while let Some(child) = children.next_if(&should_wrap) {
                run.push(child);
            }
            result.push(GeneratedChild::Anonymous(part, outer_kind, run.into()));
        } else {
            result.push(child);
        }
    }
    result
}
