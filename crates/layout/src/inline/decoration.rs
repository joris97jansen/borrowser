use std::sync::Arc;

use css::{
    ComputedStyle, Length, LengthPercentage, TextDecorationLine, TextDecorationLines,
    TextDecorationStyle, TextDecorationThickness, TextUnderlinePosition,
};

use crate::{BoxId, LayoutBox, TextMeasurer};

/// Active decoration origins shared by text fragments and their inline ancestors.
#[derive(Clone, Default)]
pub struct InlineTextDecorations(Option<Arc<DecorationOrigin>>);

struct DecorationOrigin {
    decoration: InlineTextDecoration,
    parent: InlineTextDecorations,
}

impl InlineTextDecorations {
    pub(super) fn with_origin(
        self,
        layout: &LayoutBox<'_, '_>,
        measurer: &dyn TextMeasurer,
    ) -> Self {
        let Some(decoration) =
            InlineTextDecoration::resolve(layout.box_id(), layout.style, measurer)
        else {
            return self;
        };
        Self(Some(Arc::new(DecorationOrigin {
            decoration,
            parent: self,
        })))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    /// Nearest origin first. Origins are distinct even when they specify the same line.
    pub fn iter(&self) -> impl Iterator<Item = &InlineTextDecoration> {
        std::iter::successors(self.0.as_deref(), |origin| origin.parent.0.as_deref())
            .map(|origin| &origin.decoration)
    }
}

/// Resolved CSS-pixel stroke geometry relative to the final fragment baseline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InlineTextDecoration {
    pub origin: BoxId,
    pub color: (u8, u8, u8, u8),
    pub style: TextDecorationStyle,
    pub thickness: f32,
    lines: TextDecorationLines,
    underline: f32,
    overline: f32,
    line_through: f32,
}

impl InlineTextDecoration {
    fn resolve(origin: BoxId, style: &ComputedStyle, measurer: &dyn TextMeasurer) -> Option<Self> {
        let lines = style.text_decoration_line();
        if ![
            TextDecorationLine::Underline,
            TextDecorationLine::Overline,
            TextDecorationLine::LineThrough,
        ]
        .into_iter()
        .any(|line| lines.contains(line))
        {
            return None;
        }

        let metrics = measurer.font_metrics(style);
        let Length::Px(font_size) = style.font_size();
        let thickness = match style.text_decoration_thickness() {
            TextDecorationThickness::Auto | TextDecorationThickness::FromFont => {
                metrics.underline_thickness
            }
            TextDecorationThickness::LengthPercentage(value) => resolve_size(value, font_size),
        }
        .max(1.0);

        let font_offset = -metrics.underline_position;
        let authored_offset = style
            .text_underline_offset()
            .map(|value| resolve_size(value, font_size));
        let underline = match style.text_underline_position() {
            TextUnderlinePosition::FromFont if metrics.underline_from_font => {
                font_offset + authored_offset.unwrap_or(0.0)
            }
            TextUnderlinePosition::Auto | TextUnderlinePosition::FromFont => {
                authored_offset.unwrap_or(font_offset.max(0.0))
            }
            TextUnderlinePosition::Under => metrics.descent + authored_offset.unwrap_or(0.0),
        };

        Some(Self {
            origin,
            color: style.text_decoration_color(),
            style: style.text_decoration_style(),
            thickness,
            lines,
            underline,
            overline: -metrics.ascent,
            line_through: -metrics.x_height / 2.0 - thickness / 2.0,
        })
    }

    /// Top edge of each visible stroke relative to the baseline.
    pub fn stroke_offsets(self, line: TextDecorationLine) -> impl Iterator<Item = f32> {
        let offsets = match line {
            TextDecorationLine::Underline => {
                [self.underline, self.underline + 2.0 * self.thickness]
            }
            TextDecorationLine::Overline => [self.overline, self.overline - 2.0 * self.thickness],
            TextDecorationLine::LineThrough if self.style == TextDecorationStyle::Double => [
                self.line_through - self.thickness,
                self.line_through + self.thickness,
            ],
            TextDecorationLine::LineThrough => [self.line_through; 2],
            TextDecorationLine::Blink => [0.0; 2],
        };
        let count = if line == TextDecorationLine::Blink || !self.lines.contains(line) {
            0
        } else if self.style == TextDecorationStyle::Double {
            2
        } else {
            1
        };
        offsets.into_iter().take(count)
    }
}

fn resolve_size(value: LengthPercentage, font_size: f32) -> f32 {
    let px = match value {
        LengthPercentage::Length(Length::Px(px)) => f64::from(px),
        LengthPercentage::Percentage(percent) => {
            f64::from(percent.fraction()) * f64::from(font_size)
        }
    };
    px.clamp(-16_777_216.0, 16_777_216.0) as f32
}
