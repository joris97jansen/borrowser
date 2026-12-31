use crate::Rectangle;

use super::super::progress::Progress;
use super::super::types::{AdvanceRect, InlineFragment, LineBox, LineEnd, PaintRect};
use super::state::{DocumentFlow, InlineLayoutEngine, LineOutput};

impl DocumentFlow {
    fn line_bottom(&self, ascent: f32, descent: f32) -> Progress {
        self.top.plus(ascent).plus(descent)
    }
}

impl<'m, 'style_tree, 'dom> InlineLayoutEngine<'m, 'style_tree, 'dom> {
    fn current_line_height(&self) -> f32 {
        (self.line_ascent + self.line_descent).min(f32::MAX)
    }

    fn current_line_source_range(&self) -> Option<(usize, usize)> {
        match (self.line_source_start, self.line_source_end) {
            (Some(start), Some(end)) => Some((start, end)),
            _ if self.options.preserve_empty_lines => {
                Some((self.current_line_start_idx, self.current_line_start_idx))
            }
            _ => None,
        }
    }

    fn flush_current_line(&mut self, end: LineEnd) {
        let allow_empty_line = self.options.preserve_empty_lines || end == LineEnd::ForcedBreak;
        let source_range = self.current_line_source_range();
        self.line_source_start = None;
        self.line_source_end = None;
        if self.is_first_in_line && !allow_empty_line {
            return;
        }

        if self.placed_slices != 0 {
            self.finish_line_inlines();
        }
        let (y, baseline, width) = if let Some(flow) = &self.document {
            let padding = self.options.padding;
            let top = flow.top.plus(flow.rect.y);
            let baseline = top.plus(self.line_ascent);
            let extent = flow
                .line_bottom(self.line_ascent, self.line_descent)
                .plus(padding);
            self.measured_height = extent.px();
            if self.bottom_limit.is_some_and(|h| extent.exceeds(h)) {
                // Preserve the definite-height admission rule for atomic
                // fragments. Text and inline decorations keep their overflow.
                self.line_fragments.retain(|fragment| {
                    matches!(
                        fragment.kind,
                        InlineFragment::Text { .. } | InlineFragment::Container { .. }
                    )
                });
                if self.line_fragments.is_empty() {
                    return;
                }
            }
            if self.output == LineOutput::Height {
                return;
            }
            let baseline_px = baseline.px();
            for fragment in &mut self.line_fragments {
                let mut advance = fragment.advance_rect.rect();
                let mut paint = fragment.paint_rect.rect();
                let top = baseline.plus(-fragment.ascent);
                advance.y = top.px();
                paint.y = top.plus(paint.y).px();
                fragment.advance_rect = AdvanceRect::new(advance);
                fragment.paint_rect = PaintRect::new(paint);
                fragment.baseline = baseline_px;
            }
            (top.px(), baseline_px, flow.inline.px().max(0.0))
        } else {
            let baseline = self.cursor_y + self.line_ascent;
            for frag in &mut self.line_fragments {
                let new_y = baseline - frag.ascent;
                frag.baseline = baseline;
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
        let float_available = self
            .document
            .as_ref()
            .filter(|_| !self.line_floats.is_empty())
            .map(|flow| Rectangle {
                x: Progress::default()
                    .plus(flow.rect.x)
                    .plus(flow.inline_start)
                    .px(),
                y,
                width: flow.inline_size,
                height,
            });
        self.lines.push(LineBox {
            rect: Rectangle {
                x: float_available.map_or(self.line_start_x, |band| band.x + self.options.padding),
                y,
                width,
                height,
            },
            fragments: std::mem::take(&mut self.line_fragments),
            baseline,
            float_available,
            ascent: self.line_ascent,
            descent: self.line_descent,
            end,
            source_range,
        });
    }

    fn reset_line_state(&mut self) {
        self.reset_inline_cursor();
        self.line_ascent = self.base_ascent;
        self.line_descent = self.base_descent;
        self.is_first_in_line = true;
    }

    fn move_to_next_line(&mut self, next_line_start_idx: Option<usize>) -> bool {
        if let Some(flow) = &mut self.document {
            flow.top = flow.line_bottom(self.line_ascent, self.line_descent);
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
        self.finish_and_advance(LineEnd::SoftWrap, next_line_start_idx)
    }

    fn finish_and_advance(&mut self, end: LineEnd, next_line_start_idx: Option<usize>) -> bool {
        self.flush_current_line(end);
        self.stopped = self.stopped || !self.move_to_next_line(next_line_start_idx);
        !self.stopped
    }

    pub(super) fn note_source_range(&mut self, source_range: Option<(usize, usize)>) {
        if let Some((start, end)) = source_range {
            if self.line_source_start.is_none() {
                self.line_source_start = Some(start);
            }
            self.line_source_end = Some(end);
        }
    }

    pub(super) fn layout_hard_break(&mut self, source_range: Option<(usize, usize)>) {
        if let Some((newline_start, _)) = source_range
            && self.line_source_start.is_some()
        {
            self.line_source_end = Some(newline_start);
        }
        self.finish_and_advance(LineEnd::ForcedBreak, source_range.map(|(_, end)| end));
    }

    pub(super) fn flush_final_line(&mut self) {
        let clipped = self.document.is_none()
            && self
                .bottom_limit
                .is_some_and(|limit| self.cursor_y + self.current_line_height() > limit);
        if self.stopped || clipped {
            return;
        }

        self.flush_current_line(LineEnd::EndOfContent);
    }
}
