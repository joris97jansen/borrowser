//! Logical text at the computed-style and shaping boundary.

use css::ComputedStyle;

/// One caller-delimited span of processed text with uniform computed style.
/// The caller owns source identity and the mapping from processed bytes back
/// to raw text. In particular, processed and source byte lengths can differ.
#[derive(Clone, Copy)]
pub struct TextRun<'text, 'style> {
    pub text: &'text str,
    pub style: &'style ComputedStyle,
}

impl<'text, 'style> TextRun<'text, 'style> {
    pub fn shaping_run(self) -> ShapingRun<'text, 'style> {
        ShapingRun { input: self }
    }
}

/// Input to the current scalar measurement backend. Script itemization, bidi
/// and cluster shaping are deferred, so the input remains one logical span.
#[derive(Clone, Copy)]
pub struct ShapingRun<'text, 'style> {
    input: TextRun<'text, 'style>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapingMode {
    ScalarMapping,
    DeferredUnicode,
}

impl<'text, 'style> ShapingRun<'text, 'style> {
    pub fn input(self) -> TextRun<'text, 'style> {
        self.input
    }

    /// Report the supported shaping subset independently of font coverage.
    /// A deferred span can still receive best-effort scalar advances.
    pub fn mode(self) -> ShapingMode {
        let text = self.input.text;
        if text.is_ascii() || text.chars().all(|ch| ch.is_ascii() || ch == '\u{00a0}') {
            ShapingMode::ScalarMapping
        } else {
            ShapingMode::DeferredUnicode
        }
    }
}
