use css::{Length, LengthPercentage};

use crate::containing_block::flow_reference_for_children;
use crate::{
    AvailableSize, ContainingBlock, ContainingBlockReference, FlexFormattingParticipation,
    InitialContainingBlock, InlineFormattingParticipation, LayoutBox, PositioningScheme, Rectangle,
    SignedCssPx,
};

/// Relative movement within the coordinate space where the box was laid out.
/// Atomic inline contents use their own prelayout space until line placement.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RelativePlacement {
    pub(crate) offset: Option<[f32; 2]>,
    translation: [f64; 2],
}

impl RelativePlacement {
    pub(crate) fn translate(self, rect: Rectangle) -> Rectangle {
        if self.translation == [0.0; 2] {
            return rect;
        }

        Rectangle {
            x: SignedCssPx::saturating((f64::from(rect.x) + self.translation[0]) as f32).get(),
            y: SignedCssPx::saturating((f64::from(rect.y) + self.translation[1]) as f32).get(),
            ..rect
        }
    }
}

pub(crate) fn place_relative_boxes(root: &mut LayoutBox<'_, '_>, initial: InitialContainingBlock) {
    place_box(root, initial.flow_reference(), [0.0; 2]);
}

/// Carry the selected AN3 flow reference down the generated tree. Its sizes
/// are available now, so the placement walk never needs an ancestor search.
fn place_box(layout: &mut LayoutBox<'_, '_>, reference: ContainingBlock, inherited: [f64; 2]) {
    if layout.positioning_deferred {
        return;
    }

    debug_assert!(
        reference.id == ContainingBlockReference::Initial
            || layout.containing_block().is_some_and(|id| {
                reference.id == ContainingBlockReference::ContentBox(id.box_id())
            })
    );

    let offset = (layout.positioning_scheme() == PositioningScheme::Relative
        && layout.used_content_size.is_some()
        && (layout.inline_formatting_participation() == InlineFormattingParticipation::None
            || layout.flex_formatting_participation() == FlexFormattingParticipation::FlexItem))
        .then(|| {
            let style = layout.style;
            [
                axis_offset(style.left(), style.right(), reference.inline_size),
                axis_offset(
                    style.top(),
                    style.bottom(),
                    reference.percentage_block_basis,
                ),
            ]
        });

    // The host line supplies the enclosing visual translation of an atomic
    // inline fragment. Its prelaid subtree starts a new translation there.
    let mut translation = if layout.is_line_placed_atomic() {
        [0.0; 2]
    } else {
        inherited
    };
    if let Some([x, y]) = offset {
        translation[0] += f64::from(x);
        translation[1] += f64::from(y);
    }
    layout.relative_placement = RelativePlacement {
        offset,
        translation,
    };

    if layout.children.is_empty() {
        return;
    }
    let child_reference = flow_reference_for_children(layout, false).unwrap_or(reference);
    for child in &mut layout.children {
        place_box(child, child_reference, translation);
    }
}

// Horizontal LTR flow uses left and top as the start sides. An unresolved
// percentage participates as auto, including when its opposite side is set.
fn axis_offset(
    start: Option<LengthPercentage>,
    end: Option<LengthPercentage>,
    basis: AvailableSize,
) -> f32 {
    resolve_inset(start, basis)
        .or_else(|| resolve_inset(end, basis).map(|value| -value))
        .unwrap_or(0.0)
}

fn resolve_inset(value: Option<LengthPercentage>, basis: AvailableSize) -> Option<f32> {
    match value? {
        LengthPercentage::Length(Length::Px(px)) => Some(px),
        LengthPercentage::Percentage(percent) => {
            let length = basis.definite_value()?.get() * percent.fraction();
            Some(SignedCssPx::saturating(length).get())
        }
    }
}
