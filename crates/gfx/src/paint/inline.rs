use egui::Align2;
use layout::{LayoutBox, ReplacedKind};

use super::image_placement::{Offset, PlacedRect};
use super::{PaintCtx, PaintPrimitive, PaintReplacedKind, backend_rect_from_layout_rect};

/// The semantic fragments already have final line placement. Reflow here
/// would lose ownership of runs moved into a positioned inline's slot.
pub(super) fn paint_fragment(
    primitive: &PaintPrimitive,
    layout: &LayoutBox<'_, '_>,
    offset: Offset,
    ctx: PaintCtx<'_>,
) {
    let viewport = offset.with_origin([ctx.origin.x, ctx.origin.y]);
    match primitive {
        PaintPrimitive::Text(text) => {
            let Some(font) = ctx
                .measurer
                .select(text.font_size_px, text.viewport_font)
                .font_id()
            else {
                return;
            };
            ctx.painter.text(
                viewport.start(text.rect).into(),
                Align2::LEFT_TOP,
                &text.text,
                font,
                text.color.egui(),
            );
        }
        PaintPrimitive::TextDecoration(line) => {
            let rect = backend_rect_from_layout_rect(line.placed_rect(viewport), egui::Pos2::ZERO);
            ctx.painter.rect_filled(rect, 0., line.color.egui());
        }
        PaintPrimitive::Replaced(item) => {
            if let Some(cache) = ctx.fragment_rects {
                cache
                    .borrow_mut()
                    .insert(layout.node_id(), offset.place(item.rect));
            }
            if item.kind == PaintReplacedKind::Img {
                super::images::paint_image(item.rect, layout, viewport, ctx);
            } else if let Some(kind) = layout.replaced
                && kind != ReplacedKind::Img
            {
                super::replaced::paint_replaced_fragment(
                    PlacedRect::border(layout, item.rect, viewport).bounds(),
                    layout.style,
                    kind,
                    Some(layout),
                    ctx,
                );
            }
        }
        // InlineBox is a structural marker. Its subtree follows immediately.
        _ => {}
    }
}
