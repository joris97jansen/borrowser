use css::LengthPercentage;

use crate::containing_block::resolve_inset;

use crate::{
    AvailableSize, ContainingBlock, ContainingBlockReference, FlexFormattingParticipation,
    InlineFormattingParticipation, LayoutBox, PositioningScheme, Rectangle, SignedCssPx,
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

pub(crate) fn place_relative_box(
    layout: &mut LayoutBox<'_, '_>,
    reference: ContainingBlock,
    mut translation: [f64; 2],
) -> [f64; 2] {
    debug_assert!(
        layout.positioning_scheme().is_absolutely_positioned()
            || reference.id == ContainingBlockReference::Initial
            || layout.containing_block().is_some_and(|id| {
                reference.id == ContainingBlockReference::ContentBox(id.box_id())
                    || matches!(reference.id, ContainingBlockReference::Column { container, .. } if container == id.box_id())
                    || reference.id
                        == ContainingBlockReference::GridArea {
                            grid: id.box_id(),
                            item: layout.box_id(),
                        }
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

    if let Some([x, y]) = offset {
        translation[0] += f64::from(x);
        translation[1] += f64::from(y);
    }
    layout.relative_placement = RelativePlacement {
        offset,
        translation,
    };

    translation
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
