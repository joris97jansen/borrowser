use css::ComputedStyle;

use crate::{Rectangle, TextMeasurer};

use super::super::metrics::compute_strut_metrics;
use super::super::options::InlineLayoutOptions;
use super::super::tokens::InlineToken;
use super::super::types::{LineBox, LineFragment};
use super::text::TextFragmentSpec;

// Every finite f32 is an integer multiple of 2^-149 px. Keep that integer
// in signed base-2^32 digits, least significant first. A single input uses
// at most 277 bits. Eleven digits also cover a 64-bit token count, ascent
// and descent per line, insets and translations without growing storage.
#[derive(Clone, Copy, Default)]
pub(super) struct Progress([i32; 11]);

impl Progress {
    pub(super) fn plus(mut self, value: f32) -> Self {
        let bits = value.to_bits();
        let exponent = (bits >> 23) & 0xff;
        let fraction = bits & 0x7f_ffff;
        // Subnormals have no implicit leading bit and share the scale of
        // the smallest normal. The largest shifted significand uses 55 bits.
        let significand = fraction | (u32::from(exponent != 0) << 23);
        let shift = exponent.saturating_sub(1) as usize;
        let mut carry = i64::from(significand) << (shift % 32);
        if value.is_sign_negative() {
            carry = -carry;
        }
        for digit in &mut self.0[shift / 32..] {
            carry += i64::from(*digit);
            *digit = carry as i32;
            // Subtract the signed low digit before carrying the exact rest.
            carry = (carry - i64::from(*digit)) >> 32;
            if carry == 0 {
                break;
            }
        }
        debug_assert_eq!(carry, 0);
        self
    }

    // Lower digits together have magnitude less than one unit of the
    // highest nonzero digit, so that digit determines the sign.
    fn sign(digits: &[i32]) -> i32 {
        digits
            .iter()
            .rev()
            .copied()
            .find(|&digit| digit != 0)
            .unwrap_or(0)
            .signum()
    }

    pub(super) fn px(self) -> f32 {
        let Some(high) = self.0.iter().rposition(|&digit| digit != 0) else {
            return 0.0;
        };
        let low = high.saturating_sub(1);
        let mut head = i128::from(self.0[high]);
        if high != 0 {
            head = (head << 32) + i128::from(self.0[low]);
        }

        // When a tail exists the head spans at least 32 bits. Every f32
        // midpoint is then an integer in head units. The tail can only
        // break a tie, so encode its sign as an extra bit. An exact tie
        // retains round-to-nearest-even.
        let sticky = Self::sign(&self.0[..low]);
        let rounded = (2 * head + i128::from(sticky)) as f32;
        // Each low digit skipped scales by 2^32. The extra bit halves
        // the 2^-149 unit. Use an exact normal binary64 power of two so
        // even the smallest subnormal pixel survives rescaling.
        let scale = f64::from_bits((1023 - 150 + 32 * low as u64) << 52);
        ((f64::from(rounded) * scale) as f32).clamp(-f32::MAX, f32::MAX)
    }

    pub(super) fn exceeds(self, limit: f32) -> bool {
        Self::sign(&self.plus(-limit).0) > 0
    }

    fn is_negative(self) -> bool {
        Self::sign(&self.0) < 0
    }
}

pub(super) struct DocumentFlow {
    pub(super) rect: Rectangle,
    pub(super) top: Progress,
    remaining: Progress,
}

pub(super) struct InlineLayoutEngine<'m, 'style_tree, 'dom> {
    pub(super) measurer: &'m dyn TextMeasurer,
    pub(super) options: InlineLayoutOptions,
    pub(super) line_start_x: f32,
    pub(super) max_x: f32,
    pub(super) bottom_limit: Option<f32>,
    pub(super) document: Option<DocumentFlow>,
    pub(super) measured_height: f32,
    pub(super) base_line_height: f32,
    pub(super) base_ascent: f32,
    pub(super) base_descent: f32,
    pub(super) lines: Vec<LineBox<'style_tree, 'dom>>,
    pub(super) line_fragments: Vec<LineFragment<'style_tree, 'dom>>,
    pub(super) cursor_x: f32,
    pub(super) cursor_y: f32,
    pub(super) line_ascent: f32,
    pub(super) line_descent: f32,
    pub(super) is_first_in_line: bool,
    pub(super) current_line_start_idx: usize,
    pub(super) line_source_start: Option<usize>,
    pub(super) line_source_end: Option<usize>,
    pub(super) pending_space: Option<TextFragmentSpec<'style_tree>>,
    pub(super) stopped: bool,
}

// Suppressed viewport fonts have a real zero advance. Consuming a token
// or a nonempty UTF-8 prefix makes progress even when the cursor stays put.
pub(super) fn measure_nonzero(
    measurer: &dyn TextMeasurer,
    text: &str,
    style: &ComputedStyle,
) -> f32 {
    let width = measurer.measure(text, style);
    if width.is_finite() && width > 0.0 {
        width
    } else if width == 0.0 && style.depends_on_viewport(css::PropertyId::FontSize) {
        0.0
    } else {
        1.0
    }
}

impl<'m, 'style_tree, 'dom> InlineLayoutEngine<'m, 'style_tree, 'dom> {
    pub(super) fn new(
        measurer: &'m dyn TextMeasurer,
        rect: Rectangle,
        block_style: &'style_tree ComputedStyle,
        options: InlineLayoutOptions,
        height: Option<f32>,
    ) -> Self {
        let padding = options.padding;
        let available_height = height.map(|h| h - 2.0 * padding);
        let (base_line_height, base_strut) =
            compute_strut_metrics(measurer, block_style, available_height);
        let line_start_x = rect.x + padding;

        Self {
            measurer,
            options,
            line_start_x,
            max_x: rect.x + rect.width - padding,
            bottom_limit: available_height.map(|h| rect.y + padding + h),
            document: None,
            measured_height: 0.0,
            base_line_height,
            base_ascent: base_strut.ascent,
            base_descent: base_strut.descent,
            lines: Vec::new(),
            line_fragments: Vec::new(),
            cursor_x: line_start_x,
            cursor_y: rect.y + padding,
            line_ascent: base_strut.ascent,
            line_descent: base_strut.descent,
            is_first_in_line: true,
            current_line_start_idx: 0,
            line_source_start: None,
            line_source_end: None,
            pending_space: None,
            stopped: false,
        }
    }

    pub(super) fn for_document(
        measurer: &'m dyn TextMeasurer,
        rect: Rectangle,
        block_style: &'style_tree ComputedStyle,
        height: Option<f32>,
    ) -> Self {
        let options = InlineLayoutOptions::html_defaults();
        let mut engine = Self::new(measurer, rect, block_style, options, height);
        engine.document = Some(DocumentFlow {
            rect,
            top: Progress::default().plus(options.padding),
            remaining: Progress::default(),
        });
        // Document flow compares both insets and line progress to the full
        // content height. The absolute origin participates only in output.
        engine.bottom_limit = height;
        engine.cursor_y = 0.0;
        engine.reset_inline_cursor();
        engine
    }

    pub(super) fn reset_inline_cursor(&mut self) {
        if let Some(flow) = &mut self.document {
            let insets = 2.0 * self.options.padding;
            flow.remaining = Progress::default()
                .plus(flow.rect.width.max(insets))
                .plus(-insets);
            self.cursor_x = 0.0;
        } else {
            self.cursor_x = self.line_start_x;
        }
    }

    pub(super) fn advance_inline(&mut self, width: f32) {
        if let Some(flow) = &mut self.document {
            flow.remaining = flow.remaining.plus(-width);
        } else {
            self.cursor_x += width;
        }
        self.is_first_in_line = false;
    }

    // Test the separator and the next unbreakable segment as a unit. A
    // separator only contributes an advance and text metrics if both fit.
    pub(super) fn prepare_document_run(&mut self, widths: impl IntoIterator<Item = f32>) -> bool {
        let space = self.pending_space.take();
        if self.is_first_in_line {
            return true;
        }
        let flow = self.document.as_ref().expect("document line construction");
        let remaining = flow
            .remaining
            .plus(-space.as_ref().map_or(0.0, |space| space.width));
        if widths
            .into_iter()
            .fold(remaining, |remaining, width| remaining.plus(-width))
            .is_negative()
        {
            return self.wrap_to_next_line(None);
        }
        if let Some(space) = space {
            self.push_text_fragment(space);
        }
        true
    }

    pub(super) fn layout(mut self, tokens: Vec<InlineToken<'style_tree, 'dom>>) -> Self {
        let mut tokens = tokens.into_iter().peekable();
        let mut run = Vec::new();
        while !self.stopped
            && let Some(token) = tokens.next()
        {
            match token {
                token @ InlineToken::Space { .. } if self.document.is_some() => {
                    self.pending_space = Some(self.document_text_fragment(token));
                }
                token @ InlineToken::Word { .. } if self.document.is_some() => {
                    // Style boundaries do not introduce break opportunities.
                    run.extend(
                        std::iter::once(token)
                            .chain(std::iter::from_fn(|| {
                                tokens.next_if(|item| matches!(item, InlineToken::Word { .. }))
                            }))
                            .map(|item| self.document_text_fragment(item)),
                    );
                    if self.prepare_document_run(run.iter().map(|spec| spec.width)) {
                        for spec in run.drain(..) {
                            self.push_text_fragment(spec);
                        }
                    }
                }
                InlineToken::Space {
                    style,
                    ctx,
                    source_range,
                } => self.layout_space_token(style, ctx, source_range),
                InlineToken::Word {
                    text,
                    style,
                    ctx,
                    source_range,
                } => self.layout_word_token(text, style, ctx, source_range),
                InlineToken::Box {
                    width,
                    height,
                    style,
                    ctx,
                    layout,
                } => self.layout_box_token(width, height, style, ctx, layout),
                InlineToken::Replaced {
                    width,
                    height,
                    style,
                    ctx,
                    kind,
                    layout,
                } => self.layout_replaced_token(width, height, style, ctx, kind, layout),
                InlineToken::HardBreak { source_range } => self.layout_hard_break(source_range),
            }
        }

        self.flush_final_line();
        self
    }
}
