use crate::util::{ellipsize_to_width, wrap_text_to_width};
use css::{ComputedStyle, ComputedValue, Length, PropertyId};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};
use layout::{LayoutBox, TextMeasurer};

use super::context::PaintCtx;

use super::image_placement::{Offset, fragment_owned};
use super::image_trace::{Alt, Outcome, Row};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFailure {
    Acquisition,
    Unsupported,
    Malformed,
    DecodeLimit,
    InvalidOutput,
    Worker,
    Retired,
    ManagerMismatch,
    TextureLimit,
    RetainedLimit,
    Conversion,
}

#[derive(Clone, Copy, Debug)]
pub enum ImageState {
    Missing,
    Suppressed,
    Loading,
    Decoding,
    Ready {
        texture_id: egui::TextureId,
        size_px: [u32; 2],
    },
    Error(ImageFailure),
}

#[derive(Clone, Copy)]
pub struct PaintImage {
    pub ordinal: Option<u16>,
    pub state: ImageState,
}

impl PaintImage {
    pub fn missing() -> Self {
        Self {
            ordinal: None,
            state: ImageState::Missing,
        }
    }
}

/// A query against the Browser's immutable frame borrow. Returned texture
/// identifiers are valid only during this paint call.
pub trait ImageProvider {
    fn image(
        &self,
        owner: html::internal::Id,
        presentation: &layout::ImagePresentation,
    ) -> PaintImage;
}

fn poster_size(spans: [f32; 2], raster: [u32; 2]) -> Option<[f64; 2]> {
    let [w, h] = spans.map(f64::from);
    let [x, y] = raster.map(f64::from);
    if x == 0. || y == 0. || !w.is_finite() || !h.is_finite() || w < 0. || h < 0. {
        return None;
    }
    Some(if w * y <= h * x {
        [w, w * y / x]
    } else {
        [h * x / y, h]
    })
}

pub(super) fn paint_image(
    border: layout::Rectangle,
    layout: &LayoutBox<'_, '_>,
    viewport: Offset,
    ctx: PaintCtx<'_>,
) {
    let presentation = match layout.replaced_presentation() {
        Some(layout::ReplacedElementPresentation::Image(image)) => Some(image),
        _ => None,
    };
    let alt = presentation.and_then(layout::ImagePresentation::alternative_text);
    let image = match (layout.direct_node_id(), presentation) {
        (Some(id), Some(p)) => ctx.resources.image(id, p),
        _ => PaintImage::missing(),
    };
    let poster = presentation.is_some_and(layout::ImagePresentation::is_video_poster);
    let edges = layout
        .image_box_edges_at(border, viewport.origin)
        .map(|edges| edges.translated(viewport.parts));
    let content = edges
        .map(|edges| Rect::from_min_max(edges.content_start().into(), edges.content_end().into()))
        .filter(Rect::is_finite);
    let destination = match (poster, image.state) {
        (true, ImageState::Ready { size_px, .. }) => edges
            .and_then(|edges| {
                let size = poster_size(edges.content_spans(), size_px)?;
                let [min, max] = edges.centered_content(size);
                Some(Rect::from_min_max(min.into(), max.into()))
            })
            .filter(Rect::is_finite),
        _ => content,
    };
    let clip = destination
        .zip(content)
        .map(|(r, bounds)| r.intersect(bounds).intersect(ctx.painter.clip_rect()))
        .filter(Rect::is_positive);
    let outcome = match (destination, clip) {
        (None, _) => Outcome::Invalid,
        (Some(dest), _) if !dest.is_positive() => Outcome::Empty,
        (_, None) => Outcome::Clipped,
        _ if !ctx.painter.is_visible() || ctx.painter.opacity() <= 0. => Outcome::Invisible,
        (Some(dest), Some(clip)) => {
            let painter = ctx.painter.with_clip_rect(clip);
            let fallback = |state, outcome| {
                if poster {
                    return outcome;
                }
                paint_img_fallback_placeholder(
                    &painter,
                    dest,
                    layout.style,
                    ctx.measurer,
                    state,
                    alt,
                );
                outcome
            };
            match image.state {
                ImageState::Ready { texture_id, .. } => {
                    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.));
                    painter.image(texture_id, dest, uv, Color32::WHITE);
                    Outcome::Drawn
                }
                ImageState::Loading => fallback(ImgFallbackState::Loading, Outcome::Loading),
                ImageState::Decoding => fallback(ImgFallbackState::Loading, Outcome::Decoding),
                ImageState::Error(reason) => {
                    fallback(ImgFallbackState::Error, Outcome::Failed(reason))
                }
                ImageState::Suppressed => fallback(ImgFallbackState::Missing, Outcome::Suppressed),
                ImageState::Missing => fallback(ImgFallbackState::Missing, Outcome::Missing),
            }
        }
    };
    if let Some(trace) = ctx.image_trace
        && let Ok(mut trace) = trace.try_borrow_mut()
    {
        trace.record(Row {
            poster,
            owner: image.ordinal,
            inline: fragment_owned(layout),
            alt: match alt {
                None => Alt::Absent,
                Some("") => Alt::Empty,
                Some(_) => Alt::Present,
            },
            raster: match image.state {
                ImageState::Ready { size_px, .. } => Some(size_px),
                _ => None,
            },
            destination,
            clip,
            outcome,
        });
    }
}

enum ImgFallbackState {
    Missing,
    Loading,
    Error,
}

fn paint_img_fallback_placeholder(
    painter: &Painter,
    rect: Rect,
    style: &ComputedStyle,
    measurer: &dyn TextMeasurer,
    state: ImgFallbackState,
    alt: Option<&str>,
) {
    // Placeholder box
    let (r, g, b, a) = style.background_color();
    let fill = if a > 0 {
        Color32::from_rgba_unmultiplied(r, g, b, a)
    } else {
        Color32::from_rgba_unmultiplied(220, 220, 220, 255)
    };

    painter.rect_filled(rect, 2.0, fill);
    painter.rect_stroke(
        rect,
        2.0,
        Stroke::new(1.0, Color32::from_rgb(120, 120, 120)),
        StrokeKind::Inside,
    );

    // Error decoration (subtle "broken" cross)
    if matches!(state, ImgFallbackState::Error) {
        let inset = 5.0;
        if rect.width() > inset * 2.0 && rect.height() > inset * 2.0 {
            let a = rect.min + Vec2::new(inset, inset);
            let b = rect.max - Vec2::new(inset, inset);
            let c = Pos2 { x: a.x, y: b.y };
            let d = Pos2 { x: b.x, y: a.y };

            let stroke = Stroke::new(1.5, Color32::from_rgba_unmultiplied(220, 80, 80, 140));
            painter.line_segment([a, b], stroke);
            painter.line_segment([c, d], stroke);
        }
    }

    // Text content (status + alt)
    let padding = 6.0;
    let inner = rect.shrink(padding);
    if inner.width() <= 1.0 || inner.height() <= 1.0 {
        return;
    }

    let clip_painter = painter.with_clip_rect(rect);

    let (cr, cg, cb, ca) = style.color();
    let base_text_color = Color32::from_rgba_unmultiplied(cr, cg, cb, ca);

    let status = match state {
        ImgFallbackState::Loading => Some("Loading…"),
        ImgFallbackState::Error => Some("Failed to load image"),
        ImgFallbackState::Missing => None,
    };

    let main_text = match (state, alt) {
        (ImgFallbackState::Error, Some(alt)) => Some(alt),
        (ImgFallbackState::Error, None) => Some("Broken image"),
        (ImgFallbackState::Loading, Some(alt)) => Some(alt),
        (ImgFallbackState::Loading, None) => None,
        (ImgFallbackState::Missing, Some(alt)) => Some(alt),
        (ImgFallbackState::Missing, None) => Some("IMG"),
    };

    let mut y = inner.min.y;
    let mut remaining_h = inner.height();

    if let Some(status) = status {
        let Length::Px(font_px) = style.font_size();
        let status_px = (font_px * 0.85).clamp(10.0, 12.0);
        if !safe_placeholder_font(painter, status_px) {
            return;
        }
        let Ok(status_style) = (*style).with_property(
            PropertyId::FontSize,
            ComputedValue::Length(Length::Px(status_px)),
        ) else {
            return;
        };

        let status_h = measurer.line_height(&status_style);
        if !status_h.is_finite() || status_h <= 0. {
            return;
        }
        let status_color = base_text_color.gamma_multiply(0.65);
        let font_id = match status_style.font_size() {
            Length::Px(px) => FontId::proportional(px),
        };
        clip_painter.text(
            Pos2 { x: inner.min.x, y },
            Align2::LEFT_TOP,
            status,
            font_id,
            status_color,
        );

        y += status_h;
        remaining_h = (remaining_h - status_h).max(0.0);
    }

    if let Some(text) = main_text
        && remaining_h > 1.0
    {
        paint_wrapped_text(
            &clip_painter,
            Rect::from_min_size(
                Pos2 { x: inner.min.x, y },
                Vec2::new(inner.width(), remaining_h),
            ),
            style,
            measurer,
            text,
            base_text_color,
        );
    }
}

// Measuring can already rasterize a glyph. Budget four physical ems
// for the bundled proportional and fallback faces plus pixel rounding,
// using the live atlas width rather than a logical font-size limit alone.
fn safe_placeholder_font(painter: &Painter, points: f32) -> bool {
    if !points.is_finite() || points <= 0. || points > 1024. {
        return false;
    }
    painter.fonts(|fonts| {
        let physical = points * fonts.pixels_per_point();
        physical.is_finite()
            && physical > 0.
            && physical.ceil() * 4. + 2. <= fonts.font_image_size()[0] as f32
    })
}

fn paint_wrapped_text(
    painter: &Painter,
    rect: Rect,
    style: &ComputedStyle,
    measurer: &dyn TextMeasurer,
    text: &str,
    color: Color32,
) {
    let max_w = rect.width().max(0.0);
    let max_h = rect.height().max(0.0);
    if !max_w.is_finite() || !max_h.is_finite() || max_w <= 1.0 || max_h <= 1.0 {
        return;
    }

    let Length::Px(px) = style.font_size();
    if !safe_placeholder_font(painter, px) {
        return;
    }
    let line_h = measurer.line_height(style);
    if !line_h.is_finite() || line_h <= 0. {
        return;
    }
    let max_lines = (max_h / line_h.max(1.)).floor().min(32.) as usize;
    if max_lines == 0 {
        return;
    }

    let end = text.floor_char_boundary(1024);
    let mut lines = wrap_text_to_width(measurer, style, &text[..end], max_w);
    if lines.is_empty() {
        return;
    }

    if end < text.len() || lines.len() > max_lines {
        lines.truncate(max_lines);
        if let Some(last) = lines.last_mut() {
            if !last.ends_with('…') {
                last.push('…');
            }
            *last = ellipsize_to_width(measurer, style, last.as_str(), max_w);
        }
    }

    let font_id = match style.font_size() {
        Length::Px(px) => FontId::proportional(px),
    };

    for (i, line) in lines.iter().enumerate() {
        let y = rect.min.y + (i as f32) * line_h;
        if !y.is_finite() || y > rect.max.y {
            break;
        }
        if line.is_empty() || !measurer.measure(line, style).is_finite() {
            continue;
        }
        painter.text(
            Pos2 { x: rect.min.x, y },
            Align2::LEFT_TOP,
            line,
            font_id.clone(),
            color,
        );
    }
}
