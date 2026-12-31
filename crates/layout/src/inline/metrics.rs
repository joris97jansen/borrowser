use css::{ComputedStyle, ComputedValue, Length, PropertyId};

use crate::{FontMetrics, TextMeasurer};

#[derive(Clone, Copy, Debug)]
pub(super) struct FragmentMetrics {
    pub(super) ascent: f32,
    pub(super) descent: f32,
}

impl FragmentMetrics {
    pub(super) fn height(self) -> f32 {
        self.ascent + self.descent
    }
}

fn apply_line_height(font: FontMetrics, line_height: f32) -> FragmentMetrics {
    let line_height = line_height.max(0.0);
    let glyph_height = font.ascent + font.descent;
    let half_leading = (line_height - glyph_height).max(0.0) * 0.5;
    let ascent = (half_leading + font.ascent).min(line_height);
    let descent = (line_height - ascent).max(0.0);
    FragmentMetrics { ascent, descent }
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
        descent: 0.0,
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
        descent: 0.0,
    }
}
