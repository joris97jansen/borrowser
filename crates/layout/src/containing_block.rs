use css::{Length, LengthPercentage};

use crate::{
    AvailableSize, BoxId, CssPx, DisplayBoxBehavior, InlineFormattingParticipation, LayoutBox,
    LayoutPhaseOutput, PositioningScheme, SignedCssPx,
};

/// Canvas-origin reference for continuous layout. Width-only callers have
/// no viewport height to offer as a percentage basis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InitialContainingBlock {
    width: CssPx,
    height: AvailableSize,
}

impl InitialContainingBlock {
    pub(crate) fn new(width: f32, height: Option<CssPx>) -> Self {
        Self {
            width: CssPx::new(width)
                .expect("initial containing width must be finite and nonnegative"),
            height: height.map_or(AvailableSize::Indefinite, AvailableSize::Definite),
        }
    }

    pub fn width(self) -> CssPx {
        self.width
    }

    pub fn height(self) -> AvailableSize {
        self.height
    }

    pub(crate) fn flow_reference(self) -> ContainingBlock {
        self.reference(ContainingBlockReference::Initial)
    }

    pub(crate) fn fixed_reference(self) -> ContainingBlock {
        self.reference(ContainingBlockReference::FixedViewport)
    }

    fn reference(self, id: ContainingBlockReference) -> ContainingBlock {
        ContainingBlock {
            id,
            origin: Some([0.0, 0.0]),
            inline_size: AvailableSize::Definite(self.width),
            block_size: self.height,
            percentage_block_basis: self.height,
            unsupported_inline_ancestor: None,
        }
    }
}

/// Deterministic reference identity within one Layout output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContainingBlockReference {
    Initial,
    FixedViewport,
    ContentBox(BoxId),
    GridArea { grid: BoxId, item: BoxId },
    Column { container: BoxId, index: usize },
    PaddingBox(BoxId),
}

/// The selected reference in pre-offset Layout coordinates. An unavailable
/// origin can accompany a source awaiting line placement. Deferred positioned
/// sources also have indefinite axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContainingBlock {
    pub id: ContainingBlockReference,
    pub origin: Option<[f32; 2]>,
    /// Used reference width and basis for supported inline-axis percentages.
    pub inline_size: AvailableSize,
    /// Used reference height, which can include content-dependent growth.
    pub block_size: AvailableSize,
    /// Height available to the supported block-axis percentage sizing path.
    pub percentage_block_basis: AvailableSize,
    /// The nearest positioned inline ancestor whose fragment edges are
    /// unsupported. In that case the selected reference is the initial one.
    pub unsupported_inline_ancestor: Option<BoxId>,
}

impl<'style_tree, 'dom> LayoutPhaseOutput<'style_tree, 'dom> {
    /// Resolve a generated box's reference using Layout's ancestry and used
    /// geometry. The ID must come from this output.
    pub fn containing_block_for(&self, id: BoxId) -> Option<ContainingBlock> {
        self.find_box(id)
            .map(|(layout, _)| self.containing_block_for_box(layout))
    }

    pub(crate) fn containing_block_for_box(&self, layout: &LayoutBox<'_, '_>) -> ContainingBlock {
        let initial = self.initial_containing_block();
        let scheme = layout.positioning_scheme();
        match scheme {
            PositioningScheme::Fixed => initial.fixed_reference(),
            PositioningScheme::Absolute => {
                let ancestor = layout
                    .positioned_containing_block()
                    .and_then(|id| self.find_box(id.box_id()))
                    .filter(|(ancestor, _)| {
                        ancestor.box_id() != layout.box_id()
                            && ancestor.display_behavior() != DisplayBoxBehavior::DocumentRoot
                            && ancestor.positioning_scheme() != PositioningScheme::Static
                    });
                absolute_reference(initial, ancestor)
            }
            PositioningScheme::Static | PositioningScheme::Relative | PositioningScheme::Sticky => {
                let Some(mut reference) = layout
                    .containing_block()
                    .and_then(|id| self.find_box(id.box_id()))
                    .and_then(|(ancestor, has_origin)| {
                        let reference = flow_reference_for_children(ancestor, has_origin)?;
                        let child = ancestor
                            .children
                            .partition_point(|child| child.box_id() <= layout.box_id());
                        Some(
                            if let (Some(columns), Some(child)) =
                                (&ancestor.column_layout, child.checked_sub(1))
                            {
                                column_reference(reference, columns, child)
                            } else {
                                reference
                            },
                        )
                    })
                else {
                    return initial.flow_reference();
                };
                reference = flow_reference_for_box(layout, reference);
                if layout.inline_formatting_participation() != InlineFormattingParticipation::None {
                    reference.percentage_block_basis = AvailableSize::Indefinite;
                }
                reference
            }
        }
    }

    fn find_box(&self, id: BoxId) -> Option<(&LayoutBox<'style_tree, 'dom>, bool)> {
        let mut layout = self.root();
        let mut has_origin = true;
        // Generated IDs are preorder ordinals. Projection retains their
        // order, so only the last preceding child can contain the ID.
        while layout.box_id() < id {
            let after = layout
                .children
                .partition_point(|child| child.box_id() <= id);
            layout = layout.children.get(after.checked_sub(1)?)?;
            // Atomic inline prelayout measures descendants before the line
            // supplies the translation for the entire subtree.
            if layout.is_line_placed_atomic() {
                has_origin = false;
            }
        }
        (layout.box_id() == id).then_some((layout, has_origin))
    }
}

pub(crate) fn absolute_reference(
    initial: InitialContainingBlock,
    ancestor: Option<(&LayoutBox<'_, '_>, bool)>,
) -> ContainingBlock {
    match ancestor {
        Some((ancestor, _))
            if matches!(
                ancestor.display_behavior(),
                DisplayBoxBehavior::Inline | DisplayBoxBehavior::ReplacedInline
            ) && !ancestor.establishes_containing_block() =>
        {
            ContainingBlock {
                unsupported_inline_ancestor: Some(ancestor.box_id()),
                ..initial.flow_reference()
            }
        }
        Some((ancestor, has_origin)) => reference_for_box(ancestor, BoxEdge::Padding, has_origin),
        None => initial.flow_reference(),
    }
}

pub(crate) fn flow_reference_for_children(
    layout: &LayoutBox<'_, '_>,
    has_origin: bool,
) -> Option<ContainingBlock> {
    (layout.establishes_containing_block()
        && layout.display_behavior() != DisplayBoxBehavior::DocumentRoot)
        .then(|| reference_for_box(layout, BoxEdge::Content, has_origin))
}

/// Non-positioned children of a multicol use their column's inline basis.
pub(crate) fn column_reference(
    parent: ContainingBlock,
    columns: &crate::multicol::ColumnLayout,
    child: usize,
) -> ContainingBlock {
    let (ContainingBlockReference::ContentBox(container), Some(index)) =
        (parent.id, columns.column_for_child(child))
    else {
        return parent;
    };
    ContainingBlock {
        id: ContainingBlockReference::Column { container, index },
        origin: parent.origin.map(|[x, y]| {
            [
                crate::float::coordinate(f64::from(x) + columns.geometry.inline_offset(index)),
                y,
            ]
        }),
        inline_size: AvailableSize::Definite(columns.geometry.width),
        ..parent
    }
}

/// A Grid item's normal-flow reference is its own area within the parent.
pub(crate) fn flow_reference_for_box(
    child: &LayoutBox<'_, '_>,
    parent: ContainingBlock,
) -> ContainingBlock {
    let (Some(area), ContainingBlockReference::ContentBox(grid)) = (child.grid_area, parent.id)
    else {
        return parent;
    };
    let block_size = AvailableSize::Definite(CssPx::saturating(area.height));
    ContainingBlock {
        id: ContainingBlockReference::GridArea {
            grid,
            item: child.box_id(),
        },
        origin: parent.origin.map(|[x, y]| {
            [
                SignedCssPx::saturating(x + area.x).get(),
                SignedCssPx::saturating(y + area.y).get(),
            ]
        }),
        inline_size: AvailableSize::Definite(CssPx::saturating(area.width)),
        block_size,
        percentage_block_basis: block_size,
        unsupported_inline_ancestor: None,
    }
}

enum BoxEdge {
    Content,
    Padding,
}

fn reference_for_box(
    layout: &LayoutBox<'_, '_>,
    edge: BoxEdge,
    has_origin: bool,
) -> ContainingBlock {
    let geometry = layout.content_and_padding_boxes();
    let (id, rect) = match edge {
        BoxEdge::Content => (
            ContainingBlockReference::ContentBox(layout.box_id()),
            geometry.map(|(content, _)| content),
        ),
        BoxEdge::Padding => (
            ContainingBlockReference::PaddingBox(layout.box_id()),
            geometry.map(|(_, padding)| padding),
        ),
    };
    let (origin, inline_size, block_size) = rect.map_or(
        (None, AvailableSize::Indefinite, AvailableSize::Indefinite),
        |rect| {
            (
                has_origin.then_some([rect.x, rect.y]),
                AvailableSize::Definite(CssPx::saturating(rect.width)),
                AvailableSize::Definite(CssPx::saturating(rect.height)),
            )
        },
    );
    ContainingBlock {
        id,
        origin,
        inline_size,
        block_size,
        percentage_block_basis: match edge {
            BoxEdge::Content => layout.child_block_percentage_basis,
            BoxEdge::Padding => block_size,
        },
        unsupported_inline_ancestor: None,
    }
}

pub(crate) fn resolve_inset(value: Option<LengthPercentage>, basis: AvailableSize) -> Option<f32> {
    match value? {
        LengthPercentage::Length(Length::Px(px)) => Some(px),
        LengthPercentage::Percentage(percent) => {
            let length = basis.definite_value()?.get() * percent.fraction();
            Some(SignedCssPx::saturating(length).get())
        }
    }
}
