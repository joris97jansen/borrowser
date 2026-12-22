use std::cell::RefCell;
use std::collections::HashMap;

use css::{ComputedStyle, Length};
use egui::{Color32, Context, FontId};
use layout::TextMeasurer;

/// Immutable facts for a single egui pass. Measurement itself can rasterize.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FontCapacity {
    scale: f32,
    width: usize,
}

impl FontCapacity {
    pub(crate) fn read(ctx: &Context) -> Self {
        ctx.fonts(|fonts| Self {
            scale: fonts.pixels_per_point(),
            width: fonts.font_image_size()[0],
        })
    }

    pub(crate) fn admits(self, points: f32) -> bool {
        if !points.is_finite() || points <= 0. || points > 1024. {
            return false;
        }
        let physical = points.max(0.1) * self.scale;
        physical.is_finite() && physical > 0. && physical.ceil() * 4. + 2. <= self.width as f32
    }

    fn actual(self, requested: f32) -> Option<f32> {
        if self.admits(requested) {
            return Some(requested);
        }
        if !requested.is_finite() || requested <= 0. || !self.scale.is_finite() || self.scale <= 0.
        {
            return None;
        }
        let budget = self.width.checked_sub(2)? / 4;
        let ceiling = (budget as f64 / f64::from(self.scale)) as f32;
        let mut points = requested.min(ceiling);
        // Division and the backend's f32 multiplication round separately.
        if !self.admits(points) {
            points = points.next_down();
        }
        self.admits(points).then_some(points)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FontMeasurement {
    capacity: FontCapacity,
    viewport: bool,
    actual: Option<f32>,
}

impl FontMeasurement {
    pub(crate) fn font_id(self) -> Option<FontId> {
        self.actual.map(FontId::proportional)
    }
}

/// `egui`-backed adapter for measuring text during layout.
pub struct EguiTextMeasurer {
    ctx: Context,
    frame: Option<FontCapacity>,
    space_width_cache: RefCell<HashMap<(u32, u32), f32>>,
}

impl EguiTextMeasurer {
    pub fn new(ctx: &Context) -> Self {
        Self {
            ctx: ctx.clone(),
            frame: None,
            space_width_cache: RefCell::new(HashMap::new()),
        }
    }

    pub(crate) fn for_frame(ctx: &Context) -> Self {
        Self {
            frame: Some(FontCapacity::read(ctx)),
            ..Self::new(ctx)
        }
    }

    pub(crate) fn measurement(&self, style: &ComputedStyle) -> FontMeasurement {
        let Length::Px(px) = style.font_size();
        self.select(px, style.depends_on_viewport(css::PropertyId::FontSize))
    }

    pub(crate) fn select(&self, px: f32, viewport: bool) -> FontMeasurement {
        let capacity = self.frame.unwrap_or_else(|| FontCapacity::read(&self.ctx));
        let actual = if viewport {
            capacity.actual(px)
        } else {
            Some(px)
        };
        FontMeasurement {
            capacity,
            viewport,
            actual,
        }
    }

    pub fn context(&self) -> &Context {
        &self.ctx
    }
}

impl TextMeasurer for EguiTextMeasurer {
    fn measure(&self, text: &str, style: &ComputedStyle) -> f32 {
        let measurement = self.measurement(style);
        let Some(font_id) = measurement.font_id() else {
            return 0.;
        };
        let font_px = font_id.size;

        if text == " " {
            // `Color32` does not affect text metrics; cache width per font size.
            let key = (font_px.to_bits(), measurement.capacity.scale.to_bits());
            if let Some(w) = self.space_width_cache.borrow().get(&key).copied() {
                return w;
            }

            let (r, g, b, a) = style.color();
            let color = Color32::from_rgba_unmultiplied(r, g, b, a);

            // 1) NBSP is the most stable in egui
            let nbsp = "\u{00A0}";
            let w_nbsp = self.ctx.fonts(|f| {
                f.layout_no_wrap(nbsp.to_owned(), font_id.clone(), color)
                    .rect
                    .width()
            });

            let w = if w_nbsp.is_finite() && w_nbsp > 0.0 {
                w_nbsp
            } else {
                // 2) Difference method as fallback (use chars with low kerning risk)
                let w_with = self.ctx.fonts(|f| {
                    f.layout_no_wrap(format!("x{nbsp}x"), font_id.clone(), color)
                        .rect
                        .width()
                });
                let w_without = self.ctx.fonts(|f| {
                    f.layout_no_wrap("xx".to_owned(), font_id.clone(), color)
                        .rect
                        .width()
                });
                let w = (w_with - w_without).max(0.0);

                if w.is_finite() && w > 0.0 {
                    w
                } else {
                    // 3) Absolute fallback
                    (font_px * 0.33).max(1.0)
                }
            };

            self.space_width_cache.borrow_mut().insert(key, w);
            return w;
        }

        let (r, g, b, a) = style.color();
        let color = Color32::from_rgba_unmultiplied(r, g, b, a);

        self.ctx.fonts(|f| {
            f.layout_no_wrap(text.to_owned(), font_id, color)
                .rect
                .width()
        })
    }

    fn line_height(&self, style: &ComputedStyle) -> f32 {
        let Length::Px(px) = style.font_size();
        px * 1.2
    }
}

#[cfg(test)]
pub(crate) fn compute_screen_styles(dom: &html::Node) -> css::ComputedDocumentStyle {
    let facts =
        css::MediaEnvironment::new(css::MediaTarget::Screen, Some((800., 600.)), None, None);
    let limits = css::StyleResolutionLimits::default();
    let collection = css::RuleCollection::try_new_with_media(&[], &limits, facts).unwrap();
    let resolved = css::try_resolve_document_styles_from_rule_collection_with_limits(
        dom,
        css::SelectorMatchingEnvironment::new(html::DocumentMode::NoQuirks),
        &collection,
        &limits,
    )
    .unwrap();
    css::compute_document_styles_from_resolved_styles(dom, &resolved).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actual_size_is_local_and_checked_in_physical_pixels() {
        let capacity = FontCapacity {
            scale: 3.,
            width: 2048,
        };
        assert_eq!(capacity.actual(170.), Some(170.));
        assert!(capacity.actual(171.).unwrap() < 171.);
        assert_eq!(capacity.actual(200.), capacity.actual(1024.));
        assert!(capacity.admits(capacity.actual(200.).unwrap()));
        assert_eq!(capacity.actual(0.), None);
        assert_eq!(
            FontCapacity {
                scale: 1.,
                ..capacity
            }
            .actual(200.),
            Some(200.)
        );
        assert_eq!(
            FontCapacity {
                scale: 3.,
                width: 2
            }
            .actual(1.),
            None
        );
        assert!(
            !FontCapacity {
                scale: 64.,
                ..capacity
            }
            .admits(10.)
        );
    }
}
