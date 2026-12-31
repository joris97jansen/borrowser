pub use ::text::fonts::FontMetrics;
use ::text::fonts::{FontProvider, font_metrics, measure_shaping_run};
use ::text::runs::{ShapingRun, TextRun};
use css::{ComputedStyle, Length, values::LineHeight};

/// Layout / inline layout can depend on this without knowing about egui, wgpu, etc.
pub trait TextMeasurer {
    /// Return the width of `text` in CSS px when rendered with `style`.
    fn measure(&self, text: &str, style: &ComputedStyle) -> f32;

    /// Measure a document shaping run using the active backend. The default
    /// uses the string measurer. Text controls use `measure` for their own
    /// sizing, caret offsets, and wrapping.
    fn measure_run(&self, run: ShapingRun<'_, '_>) -> f32 {
        let TextRun { text, style } = run.input();
        self.measure(text, style)
    }

    /// Return the backend’s normal line height in CSS px for this style.
    fn line_height(&self, style: &ComputedStyle) -> f32;

    /// Whether a zero result from measuring nonempty text is a valid advance.
    fn accepts_zero_advance(&self, style: &ComputedStyle) -> bool {
        style.depends_on_viewport(css::PropertyId::FontSize)
    }

    /// Return baseline and other font metrics in CSS px for this style.
    fn font_metrics(&self, style: &ComputedStyle) -> FontMetrics {
        let Length::Px(em_size) = style.font_size();
        FontMetrics::fallback(em_size)
    }
}

/// Layout input for callers that supply a static Text/Fonts inventory.
pub struct FontTextMeasurer<'provider> {
    provider: &'provider dyn FontProvider,
}

impl<'provider> FontTextMeasurer<'provider> {
    pub fn new(provider: &'provider dyn FontProvider) -> Self {
        Self { provider }
    }
}

impl TextMeasurer for FontTextMeasurer<'_> {
    fn measure(&self, text: &str, style: &ComputedStyle) -> f32 {
        self.measure_run(TextRun { text, style }.shaping_run())
    }

    fn measure_run(&self, run: ShapingRun<'_, '_>) -> f32 {
        measure_shaping_run(self.provider, run).advance_width
    }

    fn line_height(&self, style: &ComputedStyle) -> f32 {
        self.font_metrics(style).normal_line_height()
    }

    fn accepts_zero_advance(&self, _style: &ComputedStyle) -> bool {
        true
    }

    fn font_metrics(&self, style: &ComputedStyle) -> FontMetrics {
        font_metrics(self.provider, style)
    }
}

/// Resolve the preferred line height before applying line box constraints.
pub fn used_line_height(measurer: &dyn TextMeasurer, style: &ComputedStyle) -> f32 {
    match style.line_height() {
        LineHeight::Normal => measurer.line_height(style),
        LineHeight::Length(Length::Px(px)) => px,
        LineHeight::Number(number) => {
            let Length::Px(font_px) = style.font_size();
            // Leave headroom for accumulating line positions.
            (f64::from(number) * f64::from(font_px)).min(16_777_216.0) as f32
        }
    }
}

// ASCII whitespace set used for HTML-like collapsing (excludes NBSP and Unicode spaces).
pub(crate) fn is_html_ascii_whitespace(ch: char) -> bool {
    matches!(ch, ' ' | '\n' | '\t' | '\r' | '\u{0C}')
}
