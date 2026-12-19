use crate::Rectangle;

use super::super::types::{AdvanceRect, LineBox, LineFragment, PaintRect};
use super::state::{ImageFlow, InlineLayoutEngine, Progress};

impl ImageFlow {
    fn line_bottom(&self, ascent: f32, descent: f32) -> Progress {
        self.top.plus(ascent).plus(descent)
    }

    fn position_fragments(
        &self,
        fragments: &mut [LineFragment<'_, '_>],
        padding: f32,
        baseline: Progress,
    ) -> f32 {
        // Both rectangles are token-local until now. Align against the
        // unrounded baseline and retain the signed paint offsets.
        let mut inline = Progress::default();
        for frag in fragments {
            let x = inline.plus(padding).plus(self.rect.x);
            let y = baseline.plus(-frag.ascent).plus(-frag.baseline_shift);
            let mut advance = frag.advance_rect.rect();
            let mut paint = frag.paint_rect.rect();
            advance.x = x.px();
            advance.y = y.px();
            paint.x = x.plus(paint.x).px();
            paint.y = y.plus(paint.y).px();
            frag.advance_rect = AdvanceRect::new(advance);
            frag.paint_rect = PaintRect::new(paint);
            inline = inline.plus(advance.width);
        }
        inline.px()
    }
}

impl<'m, 'style_tree, 'dom> InlineLayoutEngine<'m, 'style_tree, 'dom> {
    pub(super) fn current_line_height(&self) -> f32 {
        self.line_ascent + self.line_descent
    }

    pub(super) fn current_line_source_range(
        &self,
        allow_empty_line: bool,
    ) -> Option<(usize, usize)> {
        match (self.line_source_start, self.line_source_end) {
            (Some(start), Some(end)) => Some((start, end)),
            _ if allow_empty_line => {
                Some((self.current_line_start_idx, self.current_line_start_idx))
            }
            _ => None,
        }
    }

    pub(super) fn flush_current_line(&mut self, allow_empty_line: bool) {
        let source_range = self.current_line_source_range(allow_empty_line);
        self.line_source_start = None;
        self.line_source_end = None;
        if self.line_fragments.is_empty() && !allow_empty_line {
            return;
        }

        let (y, baseline, width) = if let Some(flow) = &self.image_flow {
            let padding = self.options.padding;
            let top = flow.top.plus(flow.rect.y);
            let baseline = top.plus(self.line_ascent);
            let bottom = flow.line_bottom(self.line_ascent, self.line_descent);
            self.measured_height = bottom.plus(padding).px();
            let width = flow.position_fragments(&mut self.line_fragments, padding, baseline);
            (top.px(), baseline.px(), width)
        } else {
            let baseline = self.cursor_y + self.line_ascent;
            for frag in &mut self.line_fragments {
                let new_y = baseline - (frag.ascent + frag.baseline_shift);
                let mut advance = frag.advance_rect.rect();
                let mut paint = frag.paint_rect.rect();
                let delta = new_y - advance.y;
                advance.y = new_y;
                paint.y += delta;
                frag.advance_rect = AdvanceRect::new(advance);
                frag.paint_rect = PaintRect::new(paint);
            }
            let width = (self.cursor_x - self.line_start_x).max(0.0);
            (self.cursor_y, baseline, width)
        };

        let height = self.current_line_height().max(0.0);
        self.lines.push(LineBox {
            rect: Rectangle {
                x: self.line_start_x,
                y,
                width,
                height,
            },
            fragments: std::mem::take(&mut self.line_fragments),
            baseline,
            source_range,
        });
    }

    pub(super) fn reset_line_state(&mut self) {
        self.reset_inline_cursor();
        self.line_ascent = self.base_ascent;
        self.line_descent = self.base_descent;
        self.is_first_in_line = true;
    }

    pub(super) fn move_to_next_line(&mut self, next_line_start_idx: Option<usize>) -> bool {
        if let Some(flow) = &mut self.image_flow {
            flow.top = flow.line_bottom(self.line_ascent, self.line_descent);
            let next_bottom = flow.top.plus(self.base_line_height);
            let required = next_bottom.plus(self.options.padding);
            if self.bottom_limit.is_some_and(|h| required.exceeds(h)) {
                return false;
            }
        } else {
            self.cursor_y += self.current_line_height();
            if self
                .bottom_limit
                .is_some_and(|limit| self.cursor_y + self.base_line_height > limit)
            {
                return false;
            }
        }

        self.reset_line_state();
        if let Some(start) = next_line_start_idx {
            self.current_line_start_idx = start;
        }
        true
    }

    pub(super) fn wrap_to_next_line(&mut self, next_line_start_idx: Option<usize>) -> bool {
        self.flush_current_line(self.options.preserve_empty_lines);
        let advanced = self.move_to_next_line(next_line_start_idx);
        if !advanced {
            self.stopped = true;
        }
        advanced
    }

    pub(super) fn note_source_range(&mut self, source_range: Option<(usize, usize)>) {
        if let Some((start, end)) = source_range {
            if self.line_source_start.is_none() {
                self.line_source_start = Some(start);
            }
            self.line_source_end = Some(end);
        }
    }

    pub(super) fn end_line_at_explicit_break(&mut self, source_range: Option<(usize, usize)>) {
        if let Some((newline_start, _)) = source_range
            && self.line_source_start.is_some()
        {
            self.line_source_end = Some(newline_start);
        }
    }

    pub(super) fn flush_final_line(&mut self) {
        let clipped = self.bottom_limit.is_some_and(|limit| {
            if let Some(flow) = &self.image_flow {
                flow.line_bottom(self.line_ascent, self.line_descent)
                    .plus(self.options.padding)
                    .exceeds(limit)
            } else {
                self.cursor_y + self.current_line_height() > limit
            }
        });
        if clipped || (self.line_fragments.is_empty() && !self.options.preserve_empty_lines) {
            return;
        }

        self.flush_current_line(self.options.preserve_empty_lines);
    }
}
