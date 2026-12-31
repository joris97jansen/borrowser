use css::{ComputedStyle, ComputedValue, Length, PropertyId, values::VerticalAlign};

use crate::{FontMetrics, TextMeasurer};

use super::progress::Progress;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FragmentMetrics {
    pub(super) ascent: f32,
    pub(super) height: f32,
}

impl FragmentMetrics {
    pub(super) fn descent(self) -> f32 {
        self.height - self.ascent
    }

    fn extends_below(self, other: Self) -> bool {
        if self == other {
            return false;
        }
        // Compare the descents as differences, keeping tight authored heights
        // even when subtracting ascent in f32 would make them disappear.
        let height_delta = f64::from(self.height) - f64::from(other.height);
        let ascent_delta = f64::from(self.ascent) - f64::from(other.ascent);
        if height_delta == ascent_delta {
            return Progress::default()
                .plus(self.height)
                .plus(-other.height)
                .plus(-self.ascent)
                .exceeds(-other.ascent);
        }
        height_delta > ascent_delta
    }
}

/// Largest extent above the baseline and the box that extends furthest below.
#[derive(Clone, Copy)]
pub(super) struct BaselineMetrics {
    ascent: f32,
    deepest: FragmentMetrics,
}

impl BaselineMetrics {
    pub(super) fn new(metrics: FragmentMetrics) -> Self {
        Self {
            ascent: metrics.ascent,
            deepest: metrics,
        }
    }

    pub(super) fn include(&mut self, other: Self) {
        self.ascent = self.ascent.max(other.ascent);
        if other.deepest.extends_below(self.deepest) {
            self.deepest = other.deepest;
        }
    }
}

/// Extents before top- and bottom-aligned atomic boxes are positioned.
#[derive(Clone, Copy)]
pub(super) struct LineMetrics {
    pub(super) baseline: BaselineMetrics,
    top_height: f32,
    bottom_height: f32,
}

pub(super) struct LineExtents {
    pub(super) ascent: Progress,
    pub(super) height: Progress,
}

impl LineMetrics {
    pub(super) fn new(strut: FragmentMetrics) -> Self {
        Self {
            baseline: BaselineMetrics::new(strut),
            top_height: 0.0,
            bottom_height: 0.0,
        }
    }

    pub(super) fn include(&mut self, metrics: FragmentMetrics, align: VerticalAlign) {
        match align {
            VerticalAlign::Baseline => self.baseline.include(BaselineMetrics::new(metrics)),
            VerticalAlign::Top => self.top_height = self.top_height.max(metrics.height),
            VerticalAlign::Bottom => {
                self.bottom_height = self.bottom_height.max(metrics.height);
            }
        }
    }

    pub(super) fn resolved(self) -> LineExtents {
        let deepest = self.baseline.deepest;
        let mut ascent = Progress::default().plus(self.baseline.ascent);
        // Keep the original fragment height through the subtraction. Project
        // only after it has been added to the other line and block extents.
        let baseline_height = ascent.plus(-deepest.ascent).plus(deepest.height);
        // Minimize line height. A tall bottom-aligned box grows the line above
        // the baseline first. A taller top-aligned box takes any remaining space below.
        if self.bottom_height > 0.0 && !baseline_height.exceeds(self.bottom_height) {
            ascent = Progress::default()
                .plus(self.bottom_height)
                .plus(-deepest.height)
                .plus(deepest.ascent);
        }
        let edge_height = self.top_height.max(self.bottom_height);
        let height = if edge_height > 0.0 && !baseline_height.exceeds(edge_height) {
            Progress::default().plus(edge_height)
        } else {
            baseline_height
        };
        LineExtents { ascent, height }
    }
}

fn apply_line_height(font: FontMetrics, line_height: f32) -> FragmentMetrics {
    let line_height = line_height.max(0.0);
    let glyph_height = font.ascent + font.descent;
    // CSS 2.1 §10.8.1 distributes even negative leading around the font.
    // The baseline can fall outside the fragment when the line is very tight.
    let half_leading = (line_height - glyph_height) * 0.5;
    FragmentMetrics {
        ascent: font.ascent + half_leading,
        height: line_height,
    }
}

pub(super) fn compute_text_metrics(
    measurer: &dyn TextMeasurer,
    style: &ComputedStyle,
) -> FragmentMetrics {
    let line_height = crate::used_line_height(measurer, style);
    apply_line_height(measurer.font_metrics(style), line_height)
}

pub(super) fn compute_text_paint_metrics(
    measurer: &dyn TextMeasurer,
    style: &ComputedStyle,
    line_metrics: FragmentMetrics,
) -> FragmentMetrics {
    if style.line_height() == css::values::LineHeight::Normal {
        return line_metrics;
    }

    // An authored line height changes the space around the font's paint box.
    // The paint box still uses the normal line height at the baseline.
    apply_line_height(measurer.font_metrics(style), measurer.line_height(style))
}

pub(super) fn compute_strut_metrics(
    measurer: &dyn TextMeasurer,
    block_style: &ComputedStyle,
    available_height: Option<f32>,
) -> (f32, FragmentMetrics) {
    // Each line box has a minimum height derived from the block's font metrics,
    // even if the line contains only replaced content. This matches how browser
    // engines use a "strut" for line box construction.
    let mut font = measurer.font_metrics(block_style);
    let mut base_line_height = crate::used_line_height(measurer, block_style);

    // Clamp for extreme cases: keep at least one line visible.
    if block_style.line_height() == css::values::LineHeight::Normal
        && let Some(available_height) =
            available_height.filter(|h| *h > 0.0 && *h < base_line_height)
    {
        let strut_font_px = (font.em_size * (available_height / base_line_height)).max(8.0);
        let fake_style = block_style
            .with_property(
                PropertyId::FontSize,
                ComputedValue::Length(Length::Px(strut_font_px)),
            )
            .unwrap_or_else(|error| panic!("failed to build strut style: {error}"));
        font = measurer.font_metrics(&fake_style);
        base_line_height = crate::used_line_height(measurer, &fake_style);
    }

    let metrics = apply_line_height(font, base_line_height);
    (base_line_height, metrics)
}

pub(super) fn replaced_baseline_metrics_bottom_edge(height: f32) -> FragmentMetrics {
    // For replaced elements, CSS defines the baseline as the bottom margin edge.
    // With only box sizes available today, we treat that as the bottom edge.
    let height = height.max(0.0);
    FragmentMetrics {
        ascent: height,
        height,
    }
}

pub(super) fn inline_block_baseline_metrics_placeholder_bottom_edge(
    height: f32,
) -> FragmentMetrics {
    // CSS2.1: inline-block baseline is the baseline of its last in-flow line box;
    // if it has no in-flow line boxes, it's the bottom margin edge.
    //
    // TODO: Once inline-blocks build line boxes for their contents, compute the
    // actual last-line baseline here (instead of using the bottom edge).
    let height = height.max(0.0);
    FragmentMetrics {
        ascent: height,
        height,
    }
}
