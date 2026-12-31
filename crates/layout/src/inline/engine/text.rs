use ::text::runs::TextRun;
use css::{ComputedStyle, Length, TextDecorationLine};

use crate::Rectangle;

use super::super::breaker::break_word_prefix_end;
use super::super::breaks::visible_text;
use super::super::metrics::{FragmentMetrics, compute_text_metrics, compute_text_paint_metrics};
use super::super::tokens::{InlineContext, InlineToken};
use super::super::types::{
    AdvanceRect, InlineAction, InlineFragment, InlineTextDecoration, LineFragment, PaintRect,
};
use super::state::{InlineLayoutEngine, measure_inline_advance, normalize_inline_advance};

struct TextFragmentSpec<'style_tree> {
    container: Option<crate::BoxId>,
    source: Option<crate::BoxId>,
    text: String,
    style: &'style_tree ComputedStyle,
    decoration: Option<InlineTextDecoration>,
    action: Option<InlineAction>,
    source_range: Option<(usize, usize)>,
    width: f32,
    line_metrics: FragmentMetrics,
    paint_metrics: FragmentMetrics,
}

impl<'m, 'style_tree, 'dom> InlineLayoutEngine<'m, 'style_tree, 'dom> {
    pub(super) fn document_text_fragment(
        &self,
        token: InlineToken<'style_tree, 'dom>,
    ) -> Option<LineFragment<'style_tree, 'dom>> {
        let (text, style, ctx) = match token {
            InlineToken::Word {
                text, style, ctx, ..
            }
            | InlineToken::DocumentText {
                text, style, ctx, ..
            }
            | InlineToken::PreservedSpace {
                text, style, ctx, ..
            } => (text, style, ctx),
            InlineToken::Space { style, ctx, .. } => (String::from(" "), style, ctx),
            _ => unreachable!("only document text tokens have text metrics"),
        };
        let text = match visible_text(&text) {
            std::borrow::Cow::Borrowed(_) => text,
            std::borrow::Cow::Owned(text) => text,
        };
        self.document_text(text, style, ctx)
    }

    pub(super) fn document_text_width(&self, text: &str, style: &ComputedStyle) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let run = TextRun { text, style }.shaping_run();
        normalize_inline_advance(self.measurer, style, self.measurer.measure_run(run))
    }

    pub(super) fn document_text(
        &self,
        text: String,
        style: &'style_tree ComputedStyle,
        ctx: InlineContext,
    ) -> Option<LineFragment<'style_tree, 'dom>> {
        if text.is_empty() {
            return None;
        }
        let width = self.document_text_width(&text, style);
        let line_metrics = compute_text_metrics(self.measurer, style);
        let paint_metrics = compute_text_paint_metrics(self.measurer, style, line_metrics);
        Some(self.text_fragment(TextFragmentSpec {
            width,
            container: ctx.container,
            source: ctx.text_source,
            text,
            style,
            decoration: text_decoration_for_fragment(style, &ctx, paint_metrics.descent()),
            action: ctx.to_action(),
            source_range: None,
            line_metrics,
            paint_metrics,
        }))
    }

    pub(super) fn layout_space_token(
        &mut self,
        style: &'style_tree ComputedStyle,
        ctx: InlineContext,
        source_range: Option<(usize, usize)>,
    ) {
        if self.is_first_in_line && !self.options.preserve_leading_spaces {
            return;
        }

        let space_width = measure_inline_advance(self.measurer, " ", style);
        let fits = self.cursor_x + space_width <= self.max_x;

        if !fits && !self.is_first_in_line {
            let next_line_start_idx = source_range.map(|(start, _)| start);
            if !self.wrap_to_next_line(next_line_start_idx) {
                return;
            }

            if !self.options.preserve_leading_spaces {
                return;
            }
        }

        let line_metrics = compute_text_metrics(self.measurer, style);
        let paint_metrics = compute_text_paint_metrics(self.measurer, style, line_metrics);
        let action = ctx.to_action();
        let decoration = text_decoration_for_fragment(style, &ctx, paint_metrics.descent());

        self.push_text_fragment(TextFragmentSpec {
            container: ctx.container,
            source: ctx.text_source,
            text: " ".to_string(),
            style,
            decoration,
            action,
            source_range,
            width: space_width,
            line_metrics,
            paint_metrics,
        });
    }

    pub(super) fn layout_word_token(
        &mut self,
        text: String,
        style: &'style_tree ComputedStyle,
        ctx: InlineContext,
        source_range: Option<(usize, usize)>,
    ) {
        let line_metrics = compute_text_metrics(self.measurer, style);
        let paint_metrics = compute_text_paint_metrics(self.measurer, style, line_metrics);
        let action = ctx.to_action();
        let decoration = text_decoration_for_fragment(style, &ctx, paint_metrics.descent());

        let mut remaining_text = text;
        let mut remaining_source_start = source_range.map(|(start, _)| start);
        let remaining_source_end = source_range.map(|(_, end)| end);

        while !remaining_text.is_empty() {
            let word_width = measure_inline_advance(self.measurer, &remaining_text, style);
            let fits = self.cursor_x + word_width <= self.max_x;

            if !fits && !self.is_first_in_line {
                if !self.wrap_to_next_line(remaining_source_start) {
                    return;
                }
                continue;
            }

            if fits || !self.options.break_long_words || !self.is_first_in_line {
                let source = text_source_range(
                    remaining_source_start,
                    remaining_source_end,
                    remaining_text.len(),
                );
                self.push_text_fragment(TextFragmentSpec {
                    container: ctx.container,
                    source: ctx.text_source,
                    text: remaining_text,
                    style,
                    decoration,
                    action: action.clone(),
                    source_range: source,
                    width: word_width,
                    line_metrics,
                    paint_metrics,
                });
                break;
            }

            let available_width = (self.max_x - self.cursor_x).max(0.0);
            let split_end =
                break_word_prefix_end(self.measurer, style, &remaining_text, available_width)
                    .clamp(1, remaining_text.len());

            if split_end >= remaining_text.len() {
                let source = text_source_range(
                    remaining_source_start,
                    remaining_source_end,
                    remaining_text.len(),
                );
                self.push_text_fragment(TextFragmentSpec {
                    container: ctx.container,
                    source: ctx.text_source,
                    text: remaining_text,
                    style,
                    decoration,
                    action: action.clone(),
                    source_range: source,
                    width: word_width,
                    line_metrics,
                    paint_metrics,
                });
                break;
            }

            let rest = remaining_text.split_off(split_end);
            let prefix_text = remaining_text;
            remaining_text = rest;

            let prefix_width = measure_inline_advance(self.measurer, &prefix_text, style);
            let prefix_source = text_source_range(
                remaining_source_start,
                remaining_source_end,
                prefix_text.len(),
            );

            self.push_text_fragment(TextFragmentSpec {
                container: ctx.container,
                source: ctx.text_source,
                text: prefix_text,
                style,
                decoration,
                action: action.clone(),
                source_range: prefix_source,
                width: prefix_width,
                line_metrics,
                paint_metrics,
            });

            if let Some((_, end)) = prefix_source {
                remaining_source_start = Some(end);
            }

            if !self.wrap_to_next_line(remaining_source_start) {
                return;
            }
        }
    }

    fn push_text_fragment(&mut self, spec: TextFragmentSpec<'style_tree>) {
        self.push_fragment(self.text_fragment(spec), false);
    }

    fn text_fragment(
        &self,
        spec: TextFragmentSpec<'style_tree>,
    ) -> LineFragment<'style_tree, 'dom> {
        let advance = Rectangle {
            x: self.cursor_x,
            y: self.cursor_y,
            width: spec.width,
            height: spec.line_metrics.height,
        };

        LineFragment {
            kind: InlineFragment::Text {
                container: spec.container,
                source: spec.source,
                text: spec.text,
                style: spec.style,
                decoration: spec.decoration,
                action: spec.action,
            },
            advance_rect: AdvanceRect::new(advance),
            paint_rect: PaintRect::new(Rectangle {
                y: advance.y + (spec.line_metrics.ascent - spec.paint_metrics.ascent),
                height: spec.paint_metrics.height,
                ..advance
            }),
            source_range: spec.source_range,
            ascent: spec.line_metrics.ascent,
            descent: spec.line_metrics.descent(),
            baseline: 0.0,
        }
    }
}

fn text_decoration_for_fragment(
    style: &ComputedStyle,
    ctx: &InlineContext,
    descent: f32,
) -> Option<InlineTextDecoration> {
    let active = matches!(style.text_decoration_line(), TextDecorationLine::Underline)
        || matches!(
            ctx.active_text_decoration_line(),
            Some(TextDecorationLine::Underline)
        );
    if !active {
        return None;
    }

    let Length::Px(font_size_px) = style.font_size();
    Some(InlineTextDecoration {
        line: TextDecorationLine::Underline,
        color: style.color(),
        font_size_px,
        thickness: underline_thickness(font_size_px),
        underline_offset: underline_offset(descent),
    })
}

fn underline_thickness(font_size_px: f32) -> f32 {
    (font_size_px * 0.0625).max(1.0)
}

fn underline_offset(descent: f32) -> f32 {
    (descent * 0.35).max(1.0)
}

fn text_source_range(
    start: Option<usize>,
    end_limit: Option<usize>,
    byte_len: usize,
) -> Option<(usize, usize)> {
    start.map(|start| {
        let mut end = start.saturating_add(byte_len);
        if let Some(limit) = end_limit {
            end = end.min(limit);
        }
        (start, end)
    })
}
