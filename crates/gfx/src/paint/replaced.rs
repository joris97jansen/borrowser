use css::ComputedStyle;
use egui::{Align2, Color32, Pos2, Rect, Stroke, StrokeKind, Vec2};
use layout::inline::button_label_from_layout;
use layout::{HitKind, LayoutBox, ReplacedKind};

use super::context::PaintCtx;
use crate::input::ActiveTarget;

fn control_face(mut rect: Rect) -> Option<(Rect, f32)> {
    let side = rect.width().min(rect.height());
    if !rect.is_finite() || !side.is_finite() || side <= 0. {
        return None;
    }

    // Keep the limiting axis's projected endpoints. Only the longer axis
    // needs centering, and its midpoint must not round before the edges.
    for axis in 0..2 {
        if rect.size()[axis] > side {
            let center = f64::midpoint(f64::from(rect.min[axis]), f64::from(rect.max[axis]));
            let half = f64::from(side) * 0.5;
            rect.min[axis] = (center - half) as f32;
            rect.max[axis] = (center + half) as f32;
        }
    }
    rect.is_positive().then_some((rect, side))
}

pub(super) fn paint_replaced_fragment(
    rect: Rect,
    style: &ComputedStyle,
    kind: ReplacedKind,
    layout: Option<&LayoutBox<'_, '_>>,
    ctx: PaintCtx<'_>,
) {
    let painter = ctx.painter;
    let id = layout.map(LayoutBox::node_id);
    let state = ctx.control_state(id);

    if kind != ReplacedKind::Img
        && !state.disabled
        && id.is_some_and(|id| ctx.focused == Some(id))
        && rect.is_finite()
        && rect.is_positive()
        && !style.outline().is_paint_visible()
    {
        painter.rect_stroke(
            rect.expand(2.0),
            3.0,
            ctx.selection_stroke,
            StrokeKind::Outside,
        );
    }

    match kind {
        ReplacedKind::Button => {
            let text_color = text_color_from_style(style);

            let is_pressed = !state.disabled && id.is_some_and(|id| {
                matches!(ctx.active, Some(ActiveTarget::Hit { id: active, kind: HitKind::Button }) if active == id)
            });

            let base_fill = background_color_from_style(style, state, 230);
            let fill = if is_pressed {
                base_fill.gamma_multiply(0.9)
            } else {
                base_fill
            };

            painter.rect_filled(rect, 6.0, fill);

            let mut border_color = blend_colors(fill, text_color, 0.5);
            if is_pressed {
                border_color = border_color.gamma_multiply(0.9);
            }
            let border_color = force_opaque(border_color);
            let border_width = if is_pressed { 2.0 } else { 1.0 };
            let stroke = Stroke::new(border_width, border_color);
            painter.rect_stroke(rect, 6.0, stroke, StrokeKind::Outside);

            let mut label = "Button".to_string();
            if let Some(lb) = layout {
                label = button_label_from_layout(lb);
            }

            let offset = if is_pressed {
                Vec2::new(1.0, 1.0)
            } else {
                Vec2::ZERO
            };

            let label_color = if is_pressed {
                text_color.gamma_multiply(0.9)
            } else {
                text_color
            };
            let Some(font_id) = ctx.measurer.measurement(style).font_id() else {
                return;
            };
            painter.text(
                rect.center() + offset,
                Align2::CENTER_CENTER,
                label,
                font_id,
                label_color,
            );
        }

        ReplacedKind::InputCheckbox | ReplacedKind::InputRadio => {
            let text_color = text_color_from_style(style);

            let is_checked = id.is_some_and(|id| ctx.input_values.is_checked(id));

            let is_pressed = !state.disabled && id.is_some_and(|id| {
                matches!(ctx.active, Some(ActiveTarget::Hit { id: active, kind: HitKind::Checkbox | HitKind::Radio }) if active == id)
            });

            let Some((control_rect, side)) = control_face(rect) else {
                return;
            };

            let base_fill = background_color_from_style(style, state, 230);
            let fill = if is_pressed {
                base_fill.gamma_multiply(0.9)
            } else {
                base_fill
            };

            let glyph_color = control_glyph_color(text_color, fill);

            let border = Stroke::new(1.0, force_opaque(blend_colors(fill, text_color, 0.5)));
            let corner = (side * 0.2).min(4.0);

            match kind {
                ReplacedKind::InputCheckbox => {
                    painter.rect_filled(control_rect, corner, fill);
                    painter.rect_stroke(control_rect, corner, border, StrokeKind::Outside);

                    if is_checked {
                        let thickness = (side * 0.12).max(1.5);

                        let a = Pos2 {
                            x: control_rect.min.x + side * 0.25,
                            y: control_rect.min.y + side * 0.55,
                        };
                        let b = Pos2 {
                            x: control_rect.min.x + side * 0.45,
                            y: control_rect.min.y + side * 0.75,
                        };
                        let c = Pos2 {
                            x: control_rect.min.x + side * 0.80,
                            y: control_rect.min.y + side * 0.30,
                        };

                        let stroke = Stroke::new(thickness, glyph_color);
                        painter.line_segment([a, b], stroke);
                        painter.line_segment([b, c], stroke);
                    }
                }

                ReplacedKind::InputRadio => {
                    let center = control_rect.center();
                    let r = side * 0.5;
                    // A circle stores only center and radius. If that conversion
                    // overshoots, bound each fill and allow the outside stroke
                    // its own width while retaining the inherited clip.
                    let bounds = Rect::from_center_size(center, Vec2::splat(side));
                    let clipped_fill;
                    let clipped_stroke;
                    let (face, outline) = if control_rect.contains_rect(bounds) {
                        (painter, painter)
                    } else {
                        clipped_fill = painter.with_clip_rect(control_rect);
                        clipped_stroke = painter.with_clip_rect(control_rect.expand(border.width));
                        (&clipped_fill, &clipped_stroke)
                    };
                    face.circle_filled(center, r, fill);
                    outline.circle_stroke(center, r, border);

                    if is_checked {
                        face.circle_filled(center, r * 0.45, glyph_color);
                    }
                }

                _ => unreachable!("handled by match guard"),
            }
        }

        ReplacedKind::Select => paint_select(rect, style, state, ctx),
        ReplacedKind::Img => {}
        ReplacedKind::InputText => super::text_control::paint_input_text(rect, style, layout, ctx),
        ReplacedKind::TextArea => super::text_control::paint_textarea(rect, style, layout, ctx),
    }
}

fn paint_select(
    rect: Rect,
    style: &ComputedStyle,
    state: super::ControlPaintState<'_>,
    ctx: PaintCtx<'_>,
) {
    if !rect.is_finite() || !rect.is_positive() {
        return;
    }
    let text_color = text_color_from_style(style);
    let fill = background_color_from_style(style, state, 230);
    let painter = ctx.painter.with_clip_rect(rect);
    painter.rect_filled(rect, 3.0, fill);
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, force_opaque(blend_colors(fill, text_color, 0.5))),
        StrokeKind::Inside,
    );

    let arrow_x = rect.max.x - 9.0;
    let center_y = rect.center().y;
    if rect.width() >= 18.0 && rect.height() >= 8.0 {
        painter.add(egui::Shape::line(
            vec![
                Pos2::new(arrow_x - 3.0, center_y - 1.0),
                Pos2::new(arrow_x, center_y + 2.0),
                Pos2::new(arrow_x + 3.0, center_y - 1.0),
            ],
            Stroke::new(1.0, text_color),
        ));
    }
    if rect.width() > 22.0
        && let Some(label) = state.selected_label
        && let Some(font) = ctx.measurer.measurement(style).font_id()
    {
        let text_rect = Rect::from_min_max(rect.min, Pos2::new(arrow_x - 6.0, rect.max.y));
        painter.with_clip_rect(text_rect).text(
            Pos2::new(rect.min.x + 4.0, center_y),
            Align2::LEFT_CENTER,
            label,
            font,
            text_color,
        );
    }
}

fn text_color_from_style(style: &ComputedStyle) -> Color32 {
    let (r, g, b, a) = style.color();
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

pub(super) fn background_color_from_style(
    style: &ComputedStyle,
    state: super::ControlPaintState<'_>,
    default_gray: u8,
) -> Color32 {
    let (r, g, b, a) = style.background_color();
    if a > 0 {
        Color32::from_rgba_unmultiplied(r, g, b, a)
    } else if state.disabled {
        Color32::from_gray(200)
    } else if state.readonly {
        Color32::from_gray(238)
    } else {
        Color32::from_gray(default_gray)
    }
}

fn control_glyph_color(text_color: Color32, fill: Color32) -> Color32 {
    if text_color.a() > 0 {
        text_color
    } else {
        default_control_glyph_color(fill)
    }
}

fn default_control_glyph_color(fill: Color32) -> Color32 {
    let fill = force_opaque(fill);
    let luma = (fill.r() as u32 * 299 + fill.g() as u32 * 587 + fill.b() as u32 * 114) / 1000;

    if luma >= 128 {
        blend_rgb(fill, Color32::BLACK, 0.7)
    } else {
        blend_rgb(fill, Color32::WHITE, 0.8)
    }
}

fn blend_rgb(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| -> u8 {
        ((x as f32) + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };

    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        255,
    )
}

fn blend_colors(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| -> u8 {
        ((x as f32) + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };

    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

fn force_opaque(color: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 255)
}
