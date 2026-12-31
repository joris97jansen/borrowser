use css::{ComputedStyle, Length, values::LineHeight};

/// Layout / inline layout can depend on this without knowing about egui, wgpu, etc.
pub trait TextMeasurer {
    /// Return the width of `text` in CSS px when rendered with `style`.
    fn measure(&self, text: &str, style: &ComputedStyle) -> f32;

    /// Return the backend’s normal line height in CSS px for this style.
    fn line_height(&self, style: &ComputedStyle) -> f32;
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
