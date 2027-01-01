//! Resolve fragment anchors in document space. Project clip corners into
//! the walk's coordinate space before intersection (document coordinates
//! for structural snapshots, viewport points for immediate execution).
use layout::{InlineFormattingParticipation, LayoutBox, Rectangle};

use super::{PaintClip, PaintPrimitive};

// W7 may pre-size inline children without ever building their lines. Only
// completed block or flex placement authorizes a box anchor in its own right.
pub(super) fn box_placed(layout: &LayoutBox<'_, '_>) -> bool {
    layout.has_absolute_placement()
        || layout.has_float_placement()
        || (layout.flow_participation().contributes_to_parent_flow()
            && (layout.block_flow_placement.is_some()
                || (layout.flex_item_main_axis.is_some() && layout.flex_item_cross_axis.is_some())))
}

pub(super) fn fragment_owned(layout: &LayoutBox<'_, '_>) -> bool {
    layout.inline_formatting_participation() == InlineFormattingParticipation::AtomicInline
        && !box_placed(layout)
}

/// Preserve the nominal rectangle for structural output and the actual
/// far corner for drawing. An image can span more than one f32 precision
/// range, so its endpoints cannot be recovered from its rounded extent.
#[derive(Clone, Copy)]
pub(super) struct PlacedRect {
    pub rect: Rectangle,
    pub end: [f32; 2],
}

impl PlacedRect {
    pub fn new([x, y]: [f32; 2], [width, height]: [f32; 2], end: [f32; 2]) -> Self {
        Self {
            rect: Rectangle {
                x,
                y,
                width,
                height,
            },
            end,
        }
    }

    pub fn border(layout: &LayoutBox<'_, '_>, rect: Rectangle, offset: Offset) -> Self {
        if let Some(edges) = layout.image_box_edges_at(rect, offset.origin) {
            let edges = edges.translated(offset.parts);
            let [x, y] = edges.border_start(0.);
            return Self {
                rect: Rectangle { x, y, ..rect },
                end: edges.border_end(0.),
            };
        }
        // A translated ancestor's overflow edge can also be the result
        // of a large cancellation. Include its extent before rounding.
        Self {
            rect: offset.place(rect),
            end: offset.end(rect),
        }
    }

    pub fn bounds(self) -> egui::Rect {
        egui::Rect::from_min_max(egui::pos2(self.rect.x, self.rect.y), self.end.into())
    }
}

#[derive(Clone, Copy)]
pub(super) struct PlacedClip {
    pub clip: PaintClip,
    pub rect: PlacedRect,
}

// A finite f32 is a multiple of 2^-149. Seven signed 50-bit digits
// cover that unit through 2^201, including two f32 terms per anchor
// for any usize-sized tree. Keep the digits in CSS pixels so Layout
// can include them directly when projecting the image edges.
const DIGITS: usize = 7;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Offset {
    pub parts: [[f64; 2]; DIGITS],
    pub origin: [f32; 2],
}

impl Offset {
    pub fn plus(mut self, point: [f32; 2]) -> Self {
        for (axis, value) in point.into_iter().enumerate() {
            if value == 0. {
                continue;
            }
            let mut rest = f64::from(value);
            let mut carry = 0.;
            let mut unit = f64::from(f32::from_bits(1));
            for part in &mut self.parts {
                unit *= (1_u64 << 50) as f64;
                // Split before adding, so even a tiny existing digit
                // survives an opposing translation many orders larger.
                let high = (rest / unit).round() * unit;
                let sum = part[axis] + (rest - high) + carry;
                carry = (sum / unit).round() * unit;
                part[axis] = sum - carry;
                rest = high;
                if rest == 0. && carry == 0. {
                    break;
                }
            }
        }
        self
    }

    pub fn with_origin(self, origin: [f32; 2]) -> Self {
        Self { origin, ..self }
    }

    pub fn start(self, rect: Rectangle) -> [f32; 2] {
        if self.parts == [[0.; 2]; DIGITS] {
            return [rect.x + self.origin[0], rect.y + self.origin[1]];
        }
        let parts = self.plus(self.origin).plus([rect.x, rect.y]).parts;
        [
            parts.iter().map(|p| p[0]).sum::<f64>() as f32,
            parts.iter().map(|p| p[1]).sum::<f64>() as f32,
        ]
    }

    pub fn end(self, rect: Rectangle) -> [f32; 2] {
        if self == Self::default() {
            return [rect.x + rect.width, rect.y + rect.height];
        }
        self.plus([rect.width, rect.height]).start(rect)
    }

    pub fn place(self, rect: Rectangle) -> Rectangle {
        let [x, y] = self.start(rect);
        Rectangle { x, y, ..rect }
    }

    pub fn anchor(self, fragment: Rectangle, layout: Rectangle) -> Option<Self> {
        [fragment.x, fragment.y, layout.x, layout.y]
            .into_iter()
            .all(f32::is_finite)
            .then(|| {
                self.plus([fragment.x, fragment.y])
                    .plus([-layout.x, -layout.y])
            })
    }

    // Only the debug writers need an owned, translated copy. Immediate paint
    // consumes the borrowed primitive with a translated origin.
    pub fn for_debug(self, primitive: &PaintPrimitive) -> std::borrow::Cow<'_, PaintPrimitive> {
        if self == Self::default() {
            return std::borrow::Cow::Borrowed(primitive);
        }
        let mut result = primitive.clone();
        let rect = match &mut result {
            PaintPrimitive::Background(p) => &mut p.rect,
            PaintPrimitive::Border(p) => &mut p.rect,
            PaintPrimitive::Outline(p) => {
                [p.outer_rect.x, p.outer_rect.y] = self.plus([-p.width; 2]).start(p.border_rect);
                p.border_rect = self.place(p.border_rect);
                return std::borrow::Cow::Owned(result);
            }
            PaintPrimitive::ListMarker(p) => {
                p.rect = p.placed_rect(self);
                return std::borrow::Cow::Owned(result);
            }
            PaintPrimitive::Clip(p) => &mut p.rect,
            PaintPrimitive::ColumnRule(p) => &mut p.rect,
            PaintPrimitive::Text(p) => &mut p.rect,
            PaintPrimitive::TextDecoration(p) => {
                p.rect = p.placed_rect(self);
                return std::borrow::Cow::Owned(result);
            }
            PaintPrimitive::InlineBox(p) => &mut p.rect,
            PaintPrimitive::Replaced(p) => &mut p.rect,
        };
        *rect = self.place(*rect);
        std::borrow::Cow::Owned(result)
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Clips {
    // Index of the nearest actual clip, skipping intervening non-clipping boxes.
    pub nearest: Option<usize>,
    pub effective: Option<egui::Rect>,
}

impl Clips {
    pub fn with(self, placed: PlacedClip) -> Self {
        let bounds = placed.rect.bounds();
        Self {
            nearest: Some(placed.clip.source.box_id),
            effective: Some(
                self.effective
                    .map_or(bounds, |outer| outer.intersect(bounds)),
            ),
        }
    }
}
