use css::Length;

use crate::{LayoutBox, Rectangle};

use super::super::geometry::InlineEdge;
use super::super::metrics::{FragmentMetrics, compute_text_metrics};
use super::super::progress::Progress;
use super::super::runs::{RunItem, document_runs};
use super::super::tokens::InlineToken;
use super::super::types::{AdvanceRect, InlineFragment, LineFragment, PaintRect};
use super::state::{DocumentFlow, InlineLayoutEngine, LineOutput};

struct SliceStart {
    fragment: usize,
    advance: Progress,
    border: Progress,
}

pub(super) struct OpenInline<'layout, 'dom> {
    layout: &'layout LayoutBox<'layout, 'dom>,
    metrics: FragmentMetrics,
    active_metrics: FragmentMetrics,
    start: Option<SliceStart>,
}

fn paints_inline_slice(layout: &LayoutBox<'_, '_>) -> bool {
    let edges = layout.style.border_edges();
    layout.style.background_color().3 != 0
        || [edges.top, edges.right, edges.bottom, edges.left]
            .into_iter()
            .any(css::BorderSide::is_paint_visible)
}

enum Piece<'layout, 'dom> {
    Fragment(LineFragment<'layout, 'dom>),
    Space(LineFragment<'layout, 'dom>),
    Start(&'layout LayoutBox<'layout, 'dom>),
    End(&'layout LayoutBox<'layout, 'dom>),
    Break(Option<(usize, usize)>),
}

impl Piece<'_, '_> {
    fn widths(&self) -> [f32; 3] {
        match self {
            Self::Fragment(fragment) | Self::Space(fragment) => {
                [fragment.advance_rect.rect().width, 0.0, 0.0]
            }
            Self::Start(layout) => InlineEdge::start(layout.box_metrics()).widths(),
            Self::End(layout) => InlineEdge::end(layout.box_metrics()).widths(),
            Self::Break(_) => [0.0; 3],
        }
    }
}

impl DocumentFlow {
    fn x(&self, inline: Progress, padding: f32, offset: f32) -> f32 {
        inline.plus(padding).plus(self.rect.x).plus(offset).px()
    }

    pub(super) fn place_inline(&self, fragment: &mut LineFragment<'_, '_>, padding: f32) {
        let mut advance = fragment.advance_rect.rect();
        let mut paint = fragment.paint_rect.rect();
        advance.x = self.x(self.inline, padding, 0.0);
        paint.x = self.x(self.inline, padding, paint.x);
        fragment.advance_rect = AdvanceRect::new(advance);
        fragment.paint_rect = PaintRect::new(paint);
    }

    fn fits(&self, padding: f32, widths: impl Iterator<Item = f32>) -> bool {
        let extent = widths.fold(self.inline.plus(2.0 * padding), |extent, width| {
            extent.plus(width)
        });
        !extent.exceeds(self.rect.width.max(2.0 * padding))
    }
}

impl<'layout, 'dom> InlineLayoutEngine<'_, 'layout, 'dom> {
    pub(super) fn layout_document(&mut self, tokens: Vec<InlineToken<'layout, 'dom>>) {
        use InlineToken::*;

        let kinds: Vec<_> = tokens
            .iter()
            .map(|token| match token {
                Start(_) => RunItem::Start,
                End(_) => RunItem::End,
                Word { .. } => RunItem::Word,
                Space { .. } => RunItem::Space,
                Box { .. } | Replaced { .. } => RunItem::Atomic,
                HardBreak { .. } => RunItem::ForcedBreak,
            })
            .collect();
        let runs = document_runs(&kinds);
        let mut runs = runs.iter().peekable();
        let mut tokens = tokens.into_iter();
        let mut consumed = 0;
        let mut gap = Vec::new();
        let mut content = Vec::new();

        while !self.stopped
            && let Some(run) = runs.next()
        {
            gap.extend(
                tokens
                    .by_ref()
                    .take(run.content.start - consumed)
                    .map(|token| self.piece(token)),
            );
            content.extend(
                tokens
                    .by_ref()
                    .take(run.content.len())
                    .map(|token| self.piece(token)),
            );
            let split = run.split.saturating_sub(consumed);
            consumed = run.content.end;
            let reserved = runs.peek().map_or(0, |next| next.split - consumed);

            let closing_widths =
                tokens.as_slice()[..reserved]
                    .iter()
                    .flat_map(|token| match token {
                        Start(layout) => InlineEdge::start(layout.box_metrics()).widths(),
                        End(layout) => InlineEdge::end(layout.box_metrics()).widths(),
                        Space { .. } => [0.0; 3],
                        _ => unreachable!("gap contains only boundaries and space"),
                    });
            let wraps = !self.is_first_in_line
                && !run.content.is_empty()
                && !self.document.as_ref().expect("document flow").fits(
                    self.options.padding,
                    gap.iter()
                        .chain(&content)
                        .flat_map(Piece::widths)
                        .chain(closing_widths),
                );
            let mut gap_pieces = gap.drain(..);
            if wraps {
                for piece in gap_pieces.by_ref().take(split) {
                    if !matches!(piece, Piece::Space(_)) {
                        self.place_piece(piece);
                    }
                }
                if !self.wrap_to_next_line(None) {
                    break;
                }
            }
            for piece in gap_pieces {
                if !matches!(piece, Piece::Space(_)) || (!wraps && !self.is_first_in_line) {
                    self.place_piece(piece);
                }
            }
            let forced = if run.forced {
                let Piece::Break(range) = content.pop().expect("forced break") else {
                    unreachable!("forced break run");
                };
                Some(range)
            } else {
                None
            };
            for piece in content.drain(..) {
                self.place_piece(piece);
            }
            if let Some(range) = forced {
                for token in tokens.by_ref().take(reserved) {
                    let piece = self.piece(token);
                    self.place_piece(piece);
                }
                consumed += reserved;
                self.resume_inlines();
                self.layout_hard_break(range);
            }
        }
    }

    fn piece(&self, token: InlineToken<'layout, 'dom>) -> Piece<'layout, 'dom> {
        match token {
            InlineToken::Word { .. } => Piece::Fragment(self.document_text_fragment(token)),
            InlineToken::Space { .. } => Piece::Space(self.document_text_fragment(token)),
            InlineToken::Start(layout) => Piece::Start(layout),
            InlineToken::End(layout) => Piece::End(layout),
            InlineToken::Box {
                width,
                height,
                style,
                ctx,
                layout,
            } => Piece::Fragment(self.box_fragment(width, height, style, ctx, layout)),
            InlineToken::Replaced {
                width,
                height,
                style,
                ctx,
                kind,
                layout,
            } => Piece::Fragment(self.replaced_fragment(width, height, style, ctx, kind, layout)),
            InlineToken::HardBreak { source_range } => Piece::Break(source_range),
        }
    }

    fn place_piece(&mut self, piece: Piece<'layout, 'dom>) {
        match piece {
            Piece::Fragment(fragment) | Piece::Space(fragment) => self.push_fragment(fragment),
            Piece::Start(layout) => self.open_inline(layout),
            Piece::End(layout) => self.close_inline(InlineEdge::end(layout.box_metrics())),
            Piece::Break(_) => unreachable!("breaks finish runs"),
        }
    }

    fn open_inline(&mut self, layout: &'layout LayoutBox<'layout, 'dom>) {
        self.resume_inlines();
        let metrics = compute_text_metrics(self.measurer, layout.style);
        let active_metrics = self
            .open_inlines
            .last()
            .map_or(metrics, |parent| FragmentMetrics {
                ascent: parent.active_metrics.ascent.max(metrics.ascent),
                descent: parent.active_metrics.descent.max(metrics.descent),
            });
        let index = self.open_inlines.len();
        self.open_inlines.push(OpenInline {
            layout,
            metrics,
            active_metrics,
            start: None,
        });
        self.include_line_metrics(metrics.ascent, metrics.descent);

        let metrics = layout.box_metrics();
        let edge = InlineEdge::start(metrics);
        let flow = self.document.as_mut().expect("document flow");
        let advance = flow.inline;
        let border = advance.plus(edge.margin);
        flow.inline = border.plus(edge.border).plus(edge.padding);
        self.is_first_in_line &= edge.widths().iter().all(|&width| width == 0.0)
            && metrics.border_top == 0.0
            && metrics.border_bottom == 0.0
            && metrics.padding_top == 0.0
            && metrics.padding_bottom == 0.0;
        if self.output == LineOutput::All
            || (self.output == LineOutput::Paint && paints_inline_slice(layout))
        {
            self.slice_owners.push(index);
            self.start_slice(index, advance, border, true);
        }
    }

    fn close_inline(&mut self, edge: InlineEdge) {
        let index = self.open_inlines.len() - 1;
        if edge.widths().iter().any(|&width| width != 0.0) {
            self.resume_inlines();
            self.is_first_in_line = false;
        }
        let flow = self.document.as_mut().expect("document flow");
        let border_end = flow.inline.plus(edge.padding).plus(edge.border);
        flow.inline = border_end.plus(edge.margin);
        if self.slice_owners.last() == Some(&index) {
            if self.placed_slices == self.slice_owners.len() {
                self.finish_slice(index, border_end, true);
                self.placed_slices -= 1;
            }
            self.slice_owners.pop();
        }
        self.open_inlines.pop();
    }

    pub(super) fn resume_inlines(&mut self) {
        if let Some(inline) = self.open_inlines.last() {
            let metrics = inline.active_metrics;
            self.include_line_metrics(metrics.ascent, metrics.descent);
        }
        if self.placed_slices < self.slice_owners.len() {
            let position = self.document.as_ref().expect("document flow").inline;
            while self.placed_slices < self.slice_owners.len() {
                let index = self.slice_owners[self.placed_slices];
                self.start_slice(index, position, position, false);
            }
        }
    }

    fn start_slice(&mut self, index: usize, advance: Progress, border: Progress, first: bool) {
        let inline = &mut self.open_inlines[index];
        self.placed_slices += 1;
        let layout = inline.layout;
        let metrics = layout.box_metrics();
        let flow = self.document.as_ref().expect("document flow");
        let Length::Px(font_size) = layout.style.font_size();
        let font_ascent = font_size * 0.8;
        let advance_rect = Rectangle {
            x: flow.x(advance, self.options.padding, 0.0),
            y: 0.0,
            width: 0.0,
            height: inline.metrics.height(),
        };
        let paint_rect = Rectangle {
            x: flow.x(border, self.options.padding, 0.0),
            y: finite_px(
                f64::from(inline.metrics.ascent)
                    - f64::from(font_ascent)
                    - f64::from(metrics.padding_top)
                    - f64::from(metrics.border_top),
            ),
            width: 0.0,
            height: finite_px(
                f64::from(font_size)
                    + f64::from(metrics.padding_top)
                    + f64::from(metrics.padding_bottom)
                    + f64::from(metrics.border_top)
                    + f64::from(metrics.border_bottom),
            ),
        };
        inline.start = Some(SliceStart {
            fragment: self.line_fragments.len(),
            advance,
            border,
        });
        self.line_fragments.push(LineFragment {
            kind: InlineFragment::Container {
                layout,
                first,
                last: false,
            },
            advance_rect: AdvanceRect::new(advance_rect),
            paint_rect: PaintRect::new(paint_rect),
            source_range: None,
            ascent: inline.metrics.ascent,
            descent: inline.metrics.descent,
            baseline: 0.0,
        });
    }

    fn finish_slice(&mut self, index: usize, border_end: Progress, closes: bool) {
        let start = self.open_inlines[index]
            .start
            .take()
            .expect("placed inline slice");
        let flow = self.document.as_ref().expect("document flow");
        let fragment = &mut self.line_fragments[start.fragment];
        let InlineFragment::Container { last, .. } = &mut fragment.kind else {
            unreachable!("inline slice index");
        };
        *last = closes;
        let mut advance = fragment.advance_rect.rect();
        let mut paint = fragment.paint_rect.rect();
        advance.width = flow.inline.minus(start.advance).px().max(0.0);
        paint.width = border_end.minus(start.border).px().max(0.0);
        fragment.advance_rect = AdvanceRect::new(advance);
        fragment.paint_rect = PaintRect::new(paint);
    }

    pub(super) fn finish_line_inlines(&mut self) {
        let end = self.document.as_ref().expect("document flow").inline;
        for placed in 0..self.placed_slices {
            self.finish_slice(self.slice_owners[placed], end, false);
        }
        self.placed_slices = 0;
    }
}

fn finite_px(value: f64) -> f32 {
    (value as f32).clamp(-f32::MAX, f32::MAX)
}
