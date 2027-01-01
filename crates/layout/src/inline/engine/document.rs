use std::{collections::VecDeque, fmt::Write};

use css::{ComputedStyle, values::VerticalAlign};

use crate::float::{AvailableBand, coordinate};
use crate::{LayoutBox, Rectangle};

use super::super::breaks::{BreakAt, visible_text};
use super::super::geometry::InlineEdge;
use super::super::metrics::{BaselineMetrics, FragmentMetrics, compute_text_metrics};
use super::super::progress::{FittingAdvance, Progress};
use super::super::runs::{PreservedSpace, Run, RunItem, document_runs};
use super::super::tokens::{InlineContext, InlineToken};
use super::super::types::{AdvanceRect, InlineFragment, LineFragment, PaintRect};
use super::super::whitespace::allows_wrap;
use super::line::InlineOffset;
use super::state::{DocumentFlow, InlineLayoutEngine, LineOutput};

struct SliceStart {
    fragment: usize,
    advance: Progress,
    border: Progress,
}

pub(super) struct OpenInline<'layout, 'dom> {
    layout: &'layout LayoutBox<'layout, 'dom>,
    metrics: FragmentMetrics,
    active_metrics: BaselineMetrics,
    start: Option<SliceStart>,
}

fn paints_inline_slice(layout: &LayoutBox<'_, '_>) -> bool {
    let edges = layout.style.border_edges();
    layout.style.background_color().3 != 0
        || [edges.top, edges.right, edges.bottom, edges.left]
            .into_iter()
            .any(css::BorderSide::is_paint_visible)
}

struct EmergencyText<'layout> {
    text: String,
    style: &'layout ComputedStyle,
    ctx: InlineContext,
    breaks: Vec<BreakAt>,
    token: usize,
}

#[derive(Clone, Copy)]
struct BreakSite {
    token: usize,
    byte: usize,
    kind: &'static str,
}

enum Piece<'layout, 'dom> {
    Fragment(LineFragment<'layout, 'dom>),
    Word(LineFragment<'layout, 'dom>),
    Text(Option<LineFragment<'layout, 'dom>>, EmergencyText<'layout>),
    Invisible,
    Space(LineFragment<'layout, 'dom>),
    HangingSpace(LineFragment<'layout, 'dom>),
    Start(&'layout LayoutBox<'layout, 'dom>),
    End(&'layout LayoutBox<'layout, 'dom>),
    Break(Option<(usize, usize)>),
}

impl Piece<'_, '_> {
    fn fit_advance(extent: FittingAdvance, piece: &Self) -> FittingAdvance {
        match piece {
            Self::Fragment(fragment)
            | Self::Word(fragment)
            | Self::Text(Some(fragment), _)
            | Self::Space(fragment)
            | Self::HangingSpace(fragment) => extent.text(
                fragment.advance_rect.rect().width,
                matches!(piece, Self::HangingSpace(_)),
            ),
            Self::Start(layout) => extent.edge(InlineEdge::start(layout.box_metrics())),
            Self::End(layout) => extent.edge(InlineEdge::end(layout.box_metrics())),
            Self::Break(_) | Self::Invisible | Self::Text(None, _) => extent,
        }
    }
}

impl<'layout, 'dom> Piece<'layout, 'dom> {
    fn text_fragment(&self) -> Option<&LineFragment<'layout, 'dom>> {
        match self {
            Self::Word(fragment) | Self::Text(Some(fragment), _) => Some(fragment),
            _ => None,
        }
    }

    fn text(&self) -> Option<(crate::BoxId, &str, &'layout ComputedStyle)> {
        let InlineFragment::Text {
            source: Some(source),
            text,
            style,
            ..
        } = &self.text_fragment()?.kind
        else {
            return None;
        };
        Some((source.box_id, text, *style))
    }

    fn edge(&self) -> Option<InlineEdge> {
        match self {
            Self::Start(layout) => Some(InlineEdge::start(layout.box_metrics())),
            Self::End(layout) => Some(InlineEdge::end(layout.box_metrics())),
            _ => None,
        }
    }
}

fn last_fitting_run(start: usize, limit: usize, mut fits: impl FnMut(usize) -> bool) -> usize {
    let mut low = start;
    let mut step = 1usize;
    while low < limit {
        let mut high = start.saturating_add(step).min(limit);
        if fits(high) {
            low = high;
            step = step.saturating_mul(2);
            continue;
        }
        // Exponential probes avoid scanning the whole remaining text on
        // narrow lines. Search only the last interval that straddles the fit.
        while high - low > 1 {
            let middle = low + (high - low) / 2;
            if fits(middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        break;
    }
    low
}

impl DocumentFlow {
    pub(super) fn x(
        &self,
        position: Progress,
        padding: f32,
        paint_offset: f32,
        alignment: InlineOffset,
    ) -> f32 {
        alignment.project(
            position
                .plus(padding)
                .plus(self.inline_start)
                .plus(self.rect.x)
                .plus(paint_offset),
        )
    }

    pub(super) fn project_inline(
        &self,
        fragment: &mut LineFragment<'_, '_>,
        advance_start: Progress,
        padding: f32,
        alignment: InlineOffset,
    ) {
        let mut advance = fragment.advance_rect.rect();
        let mut paint = fragment.paint_rect.rect();
        advance.x = self.x(advance_start, padding, 0.0, alignment);
        paint.x = self.x(advance_start, padding, paint.x, alignment);
        fragment.advance_rect = AdvanceRect::new(advance);
        fragment.paint_rect = PaintRect::new(paint);
    }
}

impl<'layout, 'dom> InlineLayoutEngine<'_, 'layout, 'dom> {
    pub(super) fn layout_document(&mut self, tokens: Vec<InlineToken<'layout, 'dom>>) {
        use InlineToken::*;

        let kinds: Vec<_> = tokens
            .iter()
            .map(|token| match token {
                Start(layout) => RunItem::Start(allows_wrap(layout.style.white_space())),
                End(_) => RunItem::End,
                Word { .. } => RunItem::Word(None),
                DocumentText { before, .. } => RunItem::Word(*before),
                Space { wraps, .. } => RunItem::Space { wraps: *wraps },
                PreservedSpace {
                    mode, wraps_after, ..
                } => RunItem::Preserved(*mode, *wraps_after),
                Box { .. } | Replaced { .. } => RunItem::Atomic,
                HardBreak { .. } => RunItem::ForcedBreak,
            })
            .collect();
        let flow = self.document.as_ref().expect("document flow");
        let runs = document_runs(&kinds, flow.white_space);
        if let Some(trace) = &mut self.break_trace {
            for run in &runs {
                if let Some(kind) = run.opportunity {
                    writeln!(
                        trace,
                        "  possible token={} byte=0 kind={}",
                        run.content.start,
                        kind.label()
                    )
                    .expect("write snapshot");
                }
                if run.forced {
                    writeln!(
                        trace,
                        "  possible token={} byte=0 kind=forced",
                        run.content.end - 1
                    )
                    .expect("write snapshot");
                }
            }
            for (token, input) in tokens.iter().enumerate() {
                if let DocumentText { emergency, .. } = input {
                    for &at in emergency {
                        writeln!(
                            trace,
                            "  possible token={token} byte={} kind={}",
                            at.byte,
                            at.kind.label()
                        )
                        .expect("write snapshot");
                    }
                }
            }
        }
        let sites = runs
            .iter()
            .map(|run| {
                run.opportunity.map(|kind| BreakSite {
                    token: run.content.start,
                    byte: 0,
                    kind: kind.label(),
                })
            })
            .collect::<Vec<_>>();
        let pieces = tokens
            .into_iter()
            .enumerate()
            .map(|(index, token)| self.piece(index, token))
            .collect();
        let tail = self.place_piece_runs(pieces, &runs, &sites, &[], true);
        debug_assert!(tail.is_none(), "document runs place their final text");
    }

    fn record_break(&mut self, site: BreakSite) {
        if let Some(trace) = &mut self.break_trace {
            writeln!(
                trace,
                "  selected line={} token={} byte={} kind={}",
                self.lines.len(),
                site.token,
                site.byte,
                site.kind,
            )
            .expect("write snapshot");
        }
    }

    fn place_piece_runs(
        &mut self,
        mut pieces: VecDeque<Piece<'layout, 'dom>>,
        runs: &[Run],
        sites: &[Option<BreakSite>],
        outer_edges: &[InlineEdge],
        allow_emergency: bool,
    ) -> Option<Piece<'layout, 'dom>> {
        // Consecutive opportunities in the same source text can stay in a
        // single measured fragment when Layout does not select their breaks.
        let mut joined_until = vec![0; runs.len()];
        for (index, run) in runs.iter().enumerate().rev() {
            joined_until[index] = index;
            if let Some(next) = runs.get(index + 1)
                && !run.forced
                && run.content.end == next.content.start
                && let (Some((left, _, _)), Some((right, _, _))) = (
                    run.content
                        .end
                        .checked_sub(1)
                        .and_then(|i| pieces.get(i))
                        .and_then(Piece::text),
                    pieces.get(next.content.start).and_then(Piece::text),
                )
                && left == right
            {
                joined_until[index] = joined_until[index + 1];
            }
        }

        let mut index = 0;
        let mut consumed = 0;
        let mut selected_boundary = false;
        let mut carry = None;
        let mut content = Vec::new();
        let mut edges = Vec::new();
        let mut joined_text = String::new();
        let padding = 2.0 * self.options.padding;
        while !self.stopped
            && let Some(run) = runs.get(index)
        {
            let reserved_end = |last: usize| {
                runs.get(last + 1)
                    .map_or(pieces.len() + consumed, |next| next.split)
            };
            let starts_line = self.is_first_in_line && carry.is_none();
            let fits = |last, credit, joined_text: &mut String| {
                let tail: &Run = &runs[last];
                let end = tail.content.end - consumed;
                let flow = self.document.as_ref().expect("document flow");
                let leading = run.content.start - consumed;
                let input = carry.iter().chain(
                    pieces
                        .range(..end)
                        .enumerate()
                        .filter(|(offset, piece)| {
                            !starts_line || *offset >= leading || !matches!(piece, Piece::Space(_))
                        })
                        .map(|(_, piece)| piece),
                );
                let available = if self.line_floats.is_empty() {
                    flow.inline_size
                } else {
                    let band = self.float_band(
                        f64::from(flow.top.px()),
                        self.prospective_height(input.clone()),
                    );
                    if !starts_line
                        && (coordinate(band.inline[0]) != flow.inline_start
                            || coordinate(band.width()) != flow.inline_size)
                    {
                        return false;
                    }
                    coordinate(band.width())
                };
                let closing = pieces
                    .range(end..reserved_end(last) - consumed)
                    .filter_map(Piece::edge)
                    .chain(
                        outer_edges
                            .iter()
                            .copied()
                            .filter(|_| last + 2 == runs.len()),
                    );
                !self
                    .joined_advance(flow.inline.with_inset(padding), input, closing, joined_text)
                    .minus(credit)
                    .exceeds(available.max(padding))
            };

            let no_credit = Progress::default();
            let limit = joined_until[index];
            let mut last = index;
            if !selected_boundary {
                last =
                    last_fitting_run(index, limit, |last| fits(last, no_credit, &mut joined_text));
                if last < limit {
                    // A closing negative margin applies only when the group
                    // ends. Bound the extra probes by the reduction it can make.
                    let credit = pieces
                        .range(runs[limit].content.end - consumed..reserved_end(limit) - consumed)
                        .filter_map(Piece::edge)
                        .chain(
                            outer_edges
                                .iter()
                                .copied()
                                .filter(|_| limit + 2 == runs.len()),
                        )
                        .fold(no_credit, |credit, edge| {
                            credit.plus((-edge.margin).max(0.0))
                        });
                    if credit.px() > 0.0
                        && last_fitting_run(last, limit, |last| {
                            fits(last, credit, &mut joined_text)
                        }) == limit
                        && fits(limit, no_credit, &mut joined_text)
                    {
                        last = limit;
                    }
                }
            }

            if let Some(site) = sites[index]
                && !starts_line
                && (selected_boundary
                    || (last == index && !fits(index, no_credit, &mut joined_text)))
            {
                if let Some(piece) = carry.take() {
                    self.place_piece(piece);
                }
                for piece in pieces.drain(..run.split - consumed) {
                    if !matches!(piece, Piece::Space(_)) {
                        self.place_piece(piece);
                    }
                }
                consumed = run.split;
                selected_boundary = false;
                self.record_break(site);
                if !self.wrap_to_next_line(None) {
                    break;
                }
                // Retry from the current run with the new line's available width.
                continue;
            }

            let expand = allow_emergency
                && starts_line
                && pieces
                    .range(..runs[last].content.end - consumed)
                    .any(|piece| matches!(piece, Piece::Text(..)))
                && !fits(last, no_credit, &mut joined_text);
            let end = runs[last].content.end - consumed;
            let reserved = reserved_end(last) - consumed - end;
            edges.extend(pieces.range(end..end + reserved).filter_map(Piece::edge));
            if last + 2 == runs.len() {
                edges.extend_from_slice(outer_edges);
            }
            content.extend(carry.take());
            content.extend(
                pieces
                    .drain(..end)
                    .enumerate()
                    .filter(|(offset, piece)| {
                        !starts_line
                            || *offset >= run.content.start - consumed
                            || !matches!(piece, Piece::Space(_))
                    })
                    .map(|(_, piece)| piece),
            );
            consumed += end;

            let forced = if runs[last].forced {
                let Piece::Break(range) = content.pop().expect("forced break") else {
                    unreachable!("forced break run");
                };
                Some(range)
            } else {
                None
            };
            if expand {
                carry = self.place_emergency_runs(&mut content, &edges);
            } else {
                if starts_line && !self.line_floats.is_empty() {
                    self.seek_float_band(&content, &edges, &mut joined_text);
                }
                if !allow_emergency && last + 2 == runs.len() && reserved == 0 {
                    // Keep the last emergency slice available for the next
                    // ordinary candidate on this line.
                    return self.place_joined_pieces(&mut content, true);
                }
                self.place_joined_pieces(&mut content, false);
            }
            edges.clear();
            if let Some(range) = forced {
                if let Some(piece) = carry.take() {
                    self.place_piece(piece);
                }
                for piece in pieces.drain(..reserved) {
                    self.place_piece(piece);
                }
                consumed += reserved;
                self.resume_inlines();
                self.record_break(BreakSite {
                    token: runs[last].content.end - 1,
                    byte: 0,
                    kind: "forced",
                });
                self.layout_hard_break(range);
            }
            // The joined measurement rejected this candidate even if the
            // two text slices measured independently would appear to fit.
            selected_boundary = !expand && last < joined_until[index];
            index = last + 1;
        }
        None
    }

    fn joined_advance<'piece>(
        &self,
        mut extent: FittingAdvance,
        input: impl Iterator<Item = &'piece Piece<'layout, 'dom>>,
        closing: impl Iterator<Item = InlineEdge>,
        text: &mut String,
    ) -> Progress
    where
        'layout: 'piece,
        'dom: 'piece,
    {
        let mut pieces = input.peekable();
        while let Some(piece) = pieces.next() {
            if let Some((source, first, style)) = piece.text()
                && let Some((_, next, _)) = pieces
                    .peek()
                    .and_then(|piece| piece.text())
                    .filter(|(id, _, _)| *id == source)
            {
                text.clear();
                text.push_str(first);
                text.push_str(next);
                pieces.next();
                while let Some((_, next, _)) = pieces
                    .peek()
                    .and_then(|piece| piece.text())
                    .filter(|(id, _, _)| *id == source)
                {
                    text.push_str(next);
                    pieces.next();
                }
                extent = extent.text(self.document_text_width(text, style), false);
            } else {
                extent = Piece::fit_advance(extent, piece);
            }
        }
        closing.fold(extent, FittingAdvance::edge).fitting
    }

    fn place_joined_pieces(
        &mut self,
        content: &mut Vec<Piece<'layout, 'dom>>,
        defer_tail: bool,
    ) -> Option<Piece<'layout, 'dom>> {
        let mut pieces = content.drain(..).peekable();
        while let Some(piece) = pieces.next() {
            let piece = if let Some((source, _, _)) = piece.text()
                && pieces
                    .peek()
                    .and_then(Piece::text)
                    .is_some_and(|(id, _, _)| id == source)
            {
                let mut fragment = match piece {
                    Piece::Word(fragment) | Piece::Text(Some(fragment), _) => fragment,
                    _ => unreachable!("text piece"),
                };
                let InlineFragment::Text {
                    ref mut text,
                    style,
                    ..
                } = fragment.kind
                else {
                    unreachable!("text fragment");
                };
                while let Some((_, next, _)) = pieces
                    .peek()
                    .and_then(Piece::text)
                    .filter(|(id, _, _)| *id == source)
                {
                    text.push_str(next);
                    pieces.next();
                }
                let width = self.document_text_width(text, style);
                fragment.advance_rect = AdvanceRect::new(Rectangle {
                    width,
                    ..fragment.advance_rect.rect()
                });
                fragment.paint_rect = PaintRect::new(Rectangle {
                    width,
                    ..fragment.paint_rect.rect()
                });
                Piece::Word(fragment)
            } else {
                piece
            };
            if defer_tail && piece.text().is_some() && pieces.peek().is_none() {
                return Some(piece);
            }
            self.place_piece(piece);
        }
        None
    }

    fn place_emergency_runs(
        &mut self,
        content: &mut Vec<Piece<'layout, 'dom>>,
        closing_edges: &[InlineEdge],
    ) -> Option<Piece<'layout, 'dom>> {
        let mut pieces = VecDeque::new();
        let mut kinds = Vec::new();
        let mut sites = Vec::new();
        for piece in content.drain(..) {
            if let Piece::Text(_, text) = piece {
                let mut start = 0;
                let mut site = None;
                for next in text
                    .breaks
                    .into_iter()
                    .map(Some)
                    .chain(std::iter::once(None))
                {
                    let end = next.map_or(text.text.len(), |at| at.byte);
                    if end > start {
                        let fragment = self.document_text(
                            visible_text(&text.text[start..end]).into_owned(),
                            text.style,
                            text.ctx.clone(),
                        );
                        pieces.push_back(fragment.map_or(Piece::Invisible, Piece::Word));
                        kinds.push(RunItem::Word(site.map(|(kind, _)| kind)));
                        sites.push(site.map(|(_, site)| site));
                    }
                    site = next.map(|at| {
                        (
                            at.kind,
                            BreakSite {
                                token: text.token,
                                byte: at.byte,
                                kind: at.kind.label(),
                            },
                        )
                    });
                    start = end;
                }
                continue;
            }
            kinds.push(match &piece {
                Piece::Start(_) => RunItem::Start(false),
                Piece::End(_) => RunItem::End,
                Piece::Space(_) => RunItem::Space { wraps: false },
                _ => RunItem::Word(None),
            });
            pieces.push_back(piece);
            sites.push(None);
        }

        // A normal run has no ordinary soft opportunities. Subdivide only
        // this oversized run, retaining the usual closing-edge placement.
        let runs = document_runs(&kinds, css::values::WhiteSpace::Nowrap);
        let run_sites = runs
            .iter()
            .map(|run| sites.get(run.content.start).copied().flatten())
            .collect::<Vec<_>>();
        self.place_piece_runs(pieces, &runs, &run_sites, closing_edges, false)
    }

    fn prospective_height<'piece>(
        &self,
        pieces: impl Iterator<Item = &'piece Piece<'layout, 'dom>>,
    ) -> f64
    where
        'layout: 'piece,
        'dom: 'piece,
    {
        let mut line = self.line_metrics;
        if let Some(inline) = self.open_inlines.last() {
            line.baseline.include(inline.active_metrics);
        }
        for piece in pieces {
            let (metrics, align) = match piece {
                Piece::Fragment(fragment)
                | Piece::Word(fragment)
                | Piece::Text(Some(fragment), _)
                | Piece::Space(fragment)
                | Piece::HangingSpace(fragment) => (
                    FragmentMetrics {
                        ascent: fragment.ascent,
                        height: fragment.advance_rect.rect().height,
                    },
                    fragment.vertical_alignment(),
                ),
                Piece::Start(layout) => (
                    compute_text_metrics(self.measurer, layout.style),
                    VerticalAlign::Baseline,
                ),
                Piece::End(_) | Piece::Break(_) | Piece::Invisible | Piece::Text(None, _) => {
                    continue;
                }
            };
            line.include(metrics, align);
        }
        line.resolved().height.px_f64()
    }

    fn float_band(&self, top: f64, height: f64) -> AvailableBand {
        let flow = self.document.as_ref().expect("document flow");
        self.line_floats
            .available_band([0.0, f64::from(flow.rect.width)], [top, top + height])
    }

    fn seek_float_band(
        &mut self,
        content: &[Piece<'layout, 'dom>],
        closing_edges: &[InlineEdge],
        text: &mut String,
    ) {
        let height = self.prospective_height(content.iter());
        let width = self.joined_advance(
            FittingAdvance::default().with_inset(2.0 * self.options.padding),
            content.iter(),
            closing_edges.iter().copied(),
            text,
        );
        let original_top = self.document.as_ref().expect("document flow").top.px();
        let mut top = f64::from(original_top);
        let band = loop {
            let band = self.float_band(top, height);
            if let Some(bottom) = band.next_bottom
                && (band.width() == 0.0 || width.exceeds(coordinate(band.width())))
            {
                top = bottom;
                continue;
            }
            break band;
        };
        let flow = self.document.as_mut().expect("document flow");
        if top > f64::from(original_top) {
            let rounded = coordinate(top);
            let rounded = if f64::from(rounded) < top && rounded < f32::MAX {
                rounded.next_up()
            } else {
                rounded
            };
            flow.top = Progress::default().plus(rounded);
        }
        flow.inline_start = coordinate(band.inline[0]);
        flow.inline_size = coordinate(band.width());
    }

    fn piece(&self, index: usize, token: InlineToken<'layout, 'dom>) -> Piece<'layout, 'dom> {
        match token {
            InlineToken::PreservedSpace {
                mode: PreservedSpace::PreWrap,
                ..
            } => self
                .document_text_fragment(token)
                .map_or(Piece::Invisible, Piece::HangingSpace),
            InlineToken::DocumentText {
                text,
                style,
                ctx,
                emergency,
                ..
            } if !emergency.is_empty() => {
                let fragment =
                    self.document_text(visible_text(&text).into_owned(), style, ctx.clone());
                Piece::Text(
                    fragment,
                    EmergencyText {
                        text,
                        style,
                        ctx,
                        breaks: emergency,
                        token: index,
                    },
                )
            }
            InlineToken::DocumentText { .. } | InlineToken::Word { .. } => self
                .document_text_fragment(token)
                .map_or(Piece::Invisible, Piece::Word),
            InlineToken::PreservedSpace { .. } => self
                .document_text_fragment(token)
                .map_or(Piece::Invisible, Piece::Fragment),
            InlineToken::Space { .. } => self
                .document_text_fragment(token)
                .map_or(Piece::Invisible, Piece::Space),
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
        let hangs = matches!(piece, Piece::HangingSpace(_));
        match piece {
            Piece::Fragment(fragment)
            | Piece::Word(fragment)
            | Piece::Text(Some(fragment), _)
            | Piece::Space(fragment)
            | Piece::HangingSpace(fragment) => {
                self.push_fragment(fragment, hangs);
            }
            Piece::Start(layout) => self.open_inline(layout),
            Piece::End(layout) => self.close_inline(InlineEdge::end(layout.box_metrics())),
            Piece::Invisible | Piece::Text(None, _) => {}
            Piece::Break(_) => unreachable!("breaks finish runs"),
        }
    }

    fn open_inline(&mut self, layout: &'layout LayoutBox<'layout, 'dom>) {
        self.resume_inlines();
        let metrics = compute_text_metrics(self.measurer, layout.style);
        let baseline = BaselineMetrics::new(metrics);
        let mut active_metrics = self
            .open_inlines
            .last()
            .map_or(baseline, |parent| parent.active_metrics);
        active_metrics.include(baseline);
        let index = self.open_inlines.len();
        self.open_inlines.push(OpenInline {
            layout,
            metrics,
            active_metrics,
            start: None,
        });
        self.line_metrics.include(metrics, VerticalAlign::Baseline);

        let metrics = layout.box_metrics();
        let edge = InlineEdge::start(metrics);
        let flow = self.document.as_mut().expect("document flow");
        let advance = flow.inline.full;
        flow.inline = flow.inline.edge(edge);
        self.is_first_in_line &= edge.widths().iter().all(|&width| width == 0.0)
            && metrics.border_top == 0.0
            && metrics.border_bottom == 0.0
            && metrics.padding_top == 0.0
            && metrics.padding_bottom == 0.0;
        if self.output == LineOutput::All
            || (self.output == LineOutput::Paint && paints_inline_slice(layout))
        {
            self.slice_owners.push(index);
            self.start_slice(index, advance, edge.margin, true);
        }
    }

    fn close_inline(&mut self, edge: InlineEdge) {
        let index = self.open_inlines.len() - 1;
        if edge.widths().iter().any(|&width| width != 0.0) {
            self.resume_inlines();
            self.is_first_in_line = false;
        }
        let flow = self.document.as_mut().expect("document flow");
        let border_end = flow.inline.full.plus(edge.padding).plus(edge.border);
        flow.inline = flow.inline.edge(edge);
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
            self.line_metrics.baseline.include(metrics);
        }
        if self.placed_slices < self.slice_owners.len() {
            let position = self.document.as_ref().expect("document flow").inline.full;
            while self.placed_slices < self.slice_owners.len() {
                let index = self.slice_owners[self.placed_slices];
                self.start_slice(index, position, 0.0, false);
            }
        }
    }

    fn start_slice(&mut self, index: usize, advance: Progress, margin: f32, first: bool) {
        let inline = &mut self.open_inlines[index];
        self.placed_slices += 1;
        let layout = inline.layout;
        let metrics = layout.box_metrics();
        let font = self.measurer.font_metrics(layout.style);
        let advance_rect = Rectangle {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: inline.metrics.height,
        };
        let paint_rect = Rectangle {
            x: margin,
            y: finite_px(
                f64::from(inline.metrics.ascent)
                    - f64::from(font.ascent)
                    - f64::from(metrics.padding_top)
                    - f64::from(metrics.border_top),
            ),
            width: 0.0,
            height: finite_px(
                f64::from(font.ascent)
                    + f64::from(font.descent)
                    + f64::from(metrics.padding_top)
                    + f64::from(metrics.padding_bottom)
                    + f64::from(metrics.border_top)
                    + f64::from(metrics.border_bottom),
            ),
        };
        inline.start = Some(SliceStart {
            fragment: self.line_fragments.len(),
            advance,
            border: advance.plus(margin),
        });
        let mut fragment = LineFragment {
            kind: InlineFragment::Container {
                layout,
                first,
                last: false,
            },
            advance_rect: AdvanceRect::new(advance_rect),
            paint_rect: PaintRect::new(paint_rect),
            source_range: None,
            ascent: inline.metrics.ascent,
            descent: inline.metrics.descent(),
            baseline: 0.0,
        };
        self.prepare_inline_projection(&mut fragment, advance);
        self.line_fragments.push(fragment);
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
        advance.width = flow.inline.full.minus(start.advance).px().max(0.0);
        paint.width = border_end.minus(start.border).px().max(0.0);
        fragment.advance_rect = AdvanceRect::new(advance);
        fragment.paint_rect = PaintRect::new(paint);
    }

    pub(super) fn finish_line_inlines(&mut self) {
        let end = self.document.as_ref().expect("document flow").inline.full;
        for placed in 0..self.placed_slices {
            self.finish_slice(self.slice_owners[placed], end, false);
        }
        self.placed_slices = 0;
    }
}

fn finite_px(value: f64) -> f32 {
    (value as f32).clamp(-f32::MAX, f32::MAX)
}
