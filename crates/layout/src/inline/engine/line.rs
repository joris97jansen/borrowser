use css::values::{TextAlign, VerticalAlign};

use crate::Rectangle;

use super::super::metrics::LineMetrics;
use super::super::progress::Progress;
use super::super::types::{AdvanceRect, InlineFragment, LineBox, LineEnd, PaintRect};
use super::state::{DocumentFlow, InlineLayoutEngine, LineOutput};

#[derive(Clone, Copy)]
pub(super) enum InlineOffset {
    None,
    Full(Progress),
    Half(Progress),
}

impl InlineOffset {
    pub(super) fn project(self, position: Progress) -> f32 {
        match self {
            Self::None => position.px(),
            Self::Full(space) => position.sum(space).px(),
            // Project (2 × position + space) / 2 once, including at midpoints
            // and after cancellation against a large negative position.
            Self::Half(space) => position.sum(position).sum(space).half_px(),
        }
    }
}

impl DocumentFlow {
    pub(super) fn may_shift(&self) -> bool {
        matches!(
            self.text_align,
            TextAlign::Center | TextAlign::Right | TextAlign::End
        )
    }

    fn alignment_offset(&self, padding: f32, end: LineEnd) -> InlineOffset {
        if !self.may_shift() {
            return InlineOffset::None;
        }
        // CSS Text 3 §4.1.2: trailing pre-wrap spaces hang on a soft
        // wrap. At an explicit break or end of content, exclude only
        // the part that would overflow, leaving no positive offset.
        let aligned_width = match end {
            LineEnd::SoftWrap => self.inline.fitting,
            LineEnd::ForcedBreak | LineEnd::EndOfContent => self.inline.full,
        };
        let space = Progress::default()
            .plus(self.inline_size)
            .plus(-2.0 * padding)
            .minus(aligned_width);
        if !space.exceeds(0.0) {
            InlineOffset::None
        } else if self.text_align == TextAlign::Center {
            InlineOffset::Half(space)
        } else {
            InlineOffset::Full(space)
        }
    }
}

impl<'m, 'style_tree, 'dom> InlineLayoutEngine<'m, 'style_tree, 'dom> {
    fn current_line_height(&self) -> f32 {
        self.line_metrics.resolved().height.px()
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
        let metrics = self.line_metrics.resolved();
        let (x, y, baseline, width, alignment_offset) = if let Some(flow) = &self.document {
            let padding = self.options.padding;
            let top = flow.top.plus(flow.rect.y);
            let baseline = top.sum(metrics.ascent);
            let bottom = top.sum(metrics.height);
            let extent = flow.top.sum(metrics.height).plus(padding);
            self.measured_height = extent.px();
            if self.output == LineOutput::Height {
                self.first_baseline
                    .get_or_insert_with(|| flow.top.sum(metrics.ascent).px());
                return;
            }
            let offset = flow.alignment_offset(padding, end);
            for (index, fragment) in self.line_fragments.iter_mut().enumerate() {
                if let Some(&position) = self.pending_inline_positions.get(index) {
                    flow.project_inline(fragment, position, padding, offset);
                }
                let mut advance = fragment.advance_rect.rect();
                let mut paint = fragment.paint_rect.rect();
                let fragment_top = match fragment.vertical_alignment() {
                    VerticalAlign::Baseline => baseline.plus(-fragment.ascent),
                    VerticalAlign::Top => top,
                    VerticalAlign::Bottom => bottom.plus(-advance.height),
                };
                advance.y = fragment_top.px();
                paint.y = fragment_top.plus(paint.y).px();
                fragment.advance_rect = AdvanceRect::new(advance);
                fragment.paint_rect = PaintRect::new(paint);
                fragment.baseline = fragment_top.plus(fragment.ascent).px();
            }
            if self.bottom_limit.is_some_and(|h| extent.exceeds(h)) {
                // A definite height limits atomic placement. Text and inline
                // decorations keep their overflow.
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
            (
                flow.x(Progress::default(), padding, 0.0, offset),
                top.px(),
                baseline.px(),
                flow.inline.full.px().max(0.0),
                offset.project(Progress::default()),
            )
        } else {
            let baseline = self.cursor_y + metrics.ascent.px();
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
            (self.line_start_x, self.cursor_y, baseline, width, 0.0)
        };

        let height = metrics.height.px();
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
                x,
                y,
                width,
                height,
            },
            fragments: std::mem::take(&mut self.line_fragments),
            baseline,
            float_available,
            ascent: metrics.ascent.px(),
            descent: metrics.height.minus(metrics.ascent).px(),
            alignment_offset,
            end,
            source_range,
        });
    }

    fn reset_line_state(&mut self) {
        self.reset_inline_cursor();
        self.pending_inline_positions.clear();
        self.line_metrics = LineMetrics::new(self.base_strut);
        self.is_first_in_line = true;
    }

    fn move_to_next_line(&mut self, next_line_start_idx: Option<usize>) -> bool {
        if let Some(flow) = &mut self.document {
            flow.top = flow.top.sum(self.line_metrics.resolved().height);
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
