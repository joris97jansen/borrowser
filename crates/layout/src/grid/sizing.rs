use std::ops::Range;

use css::{
    Length, LengthPercentage,
    values::{
        AlignmentDistribution, ContentAlignment, GridTrack, GridTrackBreadth, GridTrackMaximum,
    },
};

use super::{Track, TrackAxis};
use crate::{CssPx, flex::lines::packing};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Contribution {
    pub minimum: f64,
    pub min_content: f64,
    pub max_content: f64,
}

pub(crate) struct TrackItem {
    pub span: Range<usize>,
    pub contribution: Contribution,
}

#[derive(Clone, Copy)]
pub(crate) enum SizingSpace {
    MinContent,
    MaxContent,
    Definite(f64),
}

impl SizingSpace {
    fn definite(self) -> Option<f64> {
        match self {
            Self::Definite(size) => Some(size),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct AxisLayout {
    pub tracks: Vec<TrackLayout>,
    pub gap: f64,
    pub offset: f64,
    pub extra_gap: f64,
    pub basis: Option<f64>,
    pub alignment: ContentAlignment,
}

#[derive(Debug)]
pub(crate) struct TrackLayout {
    pub size: f64,
    pub start: f64,
}

impl AxisLayout {
    pub fn area(&self, span: Range<usize>) -> (f64, f64) {
        let start = self.tracks[span.start].start;
        let gaps = gutters(self.gap + self.extra_gap, span.len());
        let size = self.tracks[span]
            .iter()
            .map(|track| track.size)
            .sum::<f64>()
            + gaps;
        (start, size)
    }
}

#[derive(Clone, Copy)]
enum Breadth {
    Fixed(f64),
    Auto,
    MinContent,
    MaxContent,
    Fraction(f64),
    FitContent(Option<f64>),
}

impl Breadth {
    fn resolve(value: &GridTrackBreadth<LengthPercentage>, basis: Option<f64>) -> Self {
        match value {
            GridTrackBreadth::Auto => Self::Auto,
            GridTrackBreadth::MinContent => Self::MinContent,
            GridTrackBreadth::MaxContent => Self::MaxContent,
            GridTrackBreadth::LengthPercentage(value) => {
                length(*value, basis).map_or(Self::Auto, Self::Fixed)
            }
        }
    }

    fn contribution(self, item: Contribution) -> Option<f64> {
        match self {
            Self::Fixed(_) | Self::Fraction(_) => None,
            Self::Auto => Some(item.minimum),
            Self::MinContent => Some(item.min_content),
            Self::MaxContent | Self::FitContent(_) => Some(item.max_content),
        }
    }
}

struct TrackSize {
    min: Breadth,
    max: Breadth,
    base: f64,
    limit: f64,
}

impl TrackSize {
    fn new(track: &Track, basis: Option<f64>) -> Self {
        let maximum = |value: &GridTrackMaximum<_, _>| match value {
            GridTrackMaximum::Breadth(value) => Breadth::resolve(value, basis),
            GridTrackMaximum::Fraction(value) => Breadth::Fraction(f64::from(*value)),
        };
        let (min, max) = match track {
            GridTrack::Breadth(GridTrackMaximum::Breadth(value)) => {
                let breadth = Breadth::resolve(value, basis);
                (breadth, breadth)
            }
            GridTrack::Breadth(value) => (Breadth::Auto, maximum(value)),
            GridTrack::MinMax(min, max) => (Breadth::resolve(min, basis), maximum(max)),
            GridTrack::FitContent(value) => {
                (Breadth::Auto, Breadth::FitContent(length(*value, basis)))
            }
        };
        let base = match min {
            Breadth::Fixed(size) => size,
            _ => 0.0,
        };
        let limit = match max {
            Breadth::Fixed(size) => size.max(base),
            _ => base,
        };
        Self {
            min,
            max,
            base,
            limit,
        }
    }

    fn flex(&self) -> Option<f64> {
        match self.max {
            Breadth::Fraction(factor) => Some(factor),
            _ => None,
        }
    }
}

fn length(value: LengthPercentage, basis: Option<f64>) -> Option<f64> {
    match value {
        LengthPercentage::Length(Length::Px(value)) => Some(f64::from(value)),
        LengthPercentage::Percentage(value) => {
            basis.map(|basis| basis * f64::from(value.fraction()))
        }
    }
}

/// A content-based automatic minimum applies only through an auto minimum
/// track, and a multi-track item must not cross a flexible track.
pub(crate) fn takes_content_minimum(
    axis: &TrackAxis,
    span: Range<usize>,
    basis: Option<f64>,
) -> bool {
    let count = span.len();
    let mut auto = false;
    for index in span {
        let track = TrackSize::new(axis.track(index), basis);
        if count > 1 && track.flex().is_some() {
            return false;
        }
        auto |= matches!(track.min, Breadth::Auto);
    }
    auto
}

impl TrackAxis {
    pub(crate) fn track_count(&self) -> usize {
        self.bounds.len()
    }

    fn track(&self, index: usize) -> &Track {
        let logical = self.bounds.start + index as i32;
        let end = self.explicit.len() as i32;
        if (0..end).contains(&logical) {
            &self.explicit[logical as usize]
        } else {
            // The final pattern entry precedes the explicit grid. The first
            // entry follows it. Cycle in both directions from those edges.
            let pattern = self.automatic.len() as i32;
            let position = if logical < 0 { logical } else { logical - end };
            &self.automatic[position.rem_euclid(pattern) as usize]
        }
    }

    pub(crate) fn indices(&self, logical: &Range<i32>) -> Range<usize> {
        (logical.start - self.bounds.start) as usize..(logical.end - self.bounds.start) as usize
    }

    pub(crate) fn intrinsic_size(&self, items: &[TrackItem], space: SizingSpace) -> CssPx {
        let gap = self.resolved_gap(None);
        let tracks = self.resolve(items, space, gap, None);
        CssPx::saturating(
            (tracks.iter().map(|track| track.base).sum::<f64>() + gutters(gap, tracks.len()))
                as f32,
        )
    }

    pub(crate) fn layout(
        &self,
        items: &[TrackItem],
        space: SizingSpace,
        extent: f64,
        alignment: ContentAlignment,
        inline: bool,
    ) -> AxisLayout {
        let basis = space.definite();
        let gap = self.resolved_gap(Some(extent));
        let tracks = self.resolve(items, space, gap, Some(extent));
        let free = extent
            - gutters(gap, tracks.len())
            - tracks.iter().map(|track| track.base).sum::<f64>();
        let stretches = matches!(
            alignment,
            ContentAlignment::Normal
                | ContentAlignment::Distribution(AlignmentDistribution::Stretch)
        );
        let auto_count = tracks
            .iter()
            .filter(|track| matches!(track.max, Breadth::Auto))
            .count();
        let stretch = if stretches && auto_count > 0 {
            free.max(0.0) / auto_count as f64
        } else {
            0.0
        };
        let (offset, extra_gap) = packing(alignment, free, tracks.len(), false, inline);
        let mut start = offset;
        let tracks = tracks
            .into_iter()
            .map(|track| {
                let size = track.base
                    + if matches!(track.max, Breadth::Auto) {
                        stretch
                    } else {
                        0.0
                    };
                let position = TrackLayout { size, start };
                start += size + gap + extra_gap;
                position
            })
            .collect();
        AxisLayout {
            tracks,
            gap,
            offset,
            extra_gap,
            basis,
            alignment,
        }
    }

    pub(crate) fn has_intrinsic_tracks(&self, basis: Option<f64>) -> bool {
        (0..self.track_count()).any(|index| {
            let track = TrackSize::new(self.track(index), basis);
            !matches!(track.min, Breadth::Fixed(_))
                || !matches!(track.max, Breadth::Fixed(_) | Breadth::Fraction(_))
                || (basis.is_none() && track.flex().is_some())
        })
    }

    fn resolved_gap(&self, basis: Option<f64>) -> f64 {
        self.gap
            .and_then(|value| length(value, basis))
            .unwrap_or(0.0)
    }

    fn resolve(
        &self,
        items: &[TrackItem],
        space: SizingSpace,
        gap: f64,
        percentage_basis: Option<f64>,
    ) -> Vec<TrackSize> {
        let mut tracks: Vec<_> = (0..self.track_count())
            .map(|index| TrackSize::new(self.track(index), percentage_basis))
            .collect();

        let mut items_by_span: Vec<_> = items.iter().collect();
        items_by_span.sort_unstable_by_key(|item| item.span.len());
        let mut planned = vec![0.0_f64; tracks.len()];
        let mut touched = Vec::new();
        for group in items_by_span.chunk_by(|a, b| a.span.len() == b.span.len()) {
            for item in group {
                let phase = if !matches!(space, SizingSpace::Definite(_)) {
                    Growth::IntrinsicMinimum
                } else {
                    Growth::Base
                };
                plan_growth(&tracks, item, gap, phase, &mut planned, &mut touched);
            }
            for index in touched.drain(..) {
                let track = &mut tracks[index];
                track.base += std::mem::take(&mut planned[index]);
                track.limit = track.limit.max(track.base);
            }
            if !matches!(space, SizingSpace::MinContent) {
                for item in group {
                    plan_growth(
                        &tracks,
                        item,
                        gap,
                        Growth::Limit,
                        &mut planned,
                        &mut touched,
                    );
                }
                for index in touched.drain(..) {
                    tracks[index].limit += std::mem::take(&mut planned[index]);
                }
            }
        }
        let gap_total = gutters(gap, tracks.len());
        match space {
            SizingSpace::MinContent => {}
            SizingSpace::MaxContent => {
                for track in &mut tracks {
                    track.base = track.limit;
                }
                let mut fraction = tracks
                    .iter()
                    .filter_map(|track| track.flex().map(|factor| track.base / factor.max(1.0)))
                    .fold(0.0_f64, f64::max);
                let mut flexible = Vec::new();
                for item in items {
                    let spanned = &tracks[item.span.clone()];
                    if spanned.iter().any(|track| track.flex().is_some()) {
                        fraction = fraction.max(find_fraction(
                            spanned,
                            item.contribution.max_content - gutters(gap, spanned.len()),
                            &mut flexible,
                        ));
                    }
                }
                apply_fraction(&mut tracks, fraction);
            }
            SizingSpace::Definite(extent) => {
                let room = extent - gap_total;
                maximize_tracks(&mut tracks, room);
                let fraction = find_fraction(&tracks, room, &mut Vec::new());
                apply_fraction(&mut tracks, fraction);
            }
        }
        tracks
    }
}

fn gutters(gap: f64, count: usize) -> f64 {
    gap * count.saturating_sub(1) as f64
}

#[derive(Clone, Copy)]
enum Growth {
    Base,
    IntrinsicMinimum,
    Limit,
}

fn plan_growth(
    tracks: &[TrackSize],
    item: &TrackItem,
    gap: f64,
    phase: Growth,
    planned: &mut [f64],
    touched: &mut Vec<usize>,
) {
    let limits = matches!(phase, Growth::Limit);
    let spanned = &tracks[item.span.clone()];
    let crosses_flex = spanned.iter().any(|track| track.flex().is_some());
    let positive_flex = spanned
        .iter()
        .any(|track| track.flex().is_some_and(|factor| factor > 0.0));
    let weight = |track: &TrackSize| match (crosses_flex, positive_flex, track.flex()) {
        (false, _, _) | (true, false, Some(_)) => 1.0,
        (true, _, factor) => factor.unwrap_or(0.0),
    };
    let contribution = |track: &TrackSize| {
        if limits {
            match track.max {
                Breadth::Auto => Some(item.contribution.max_content),
                max => max.contribution(item.contribution),
            }
        } else {
            let minimum = match (phase, track.min) {
                (Growth::IntrinsicMinimum, Breadth::Auto) => item.contribution.min_content,
                _ => track.min.contribution(item.contribution)?,
            };
            Some(match (track.min, track.max, spanned.len()) {
                (Breadth::Auto, Breadth::Fixed(max), 1) => minimum.min(max),
                _ => minimum,
            })
        }
    };
    let min_size = |track: &TrackSize| if limits { track.limit } else { track.base };
    let current = spanned.iter().map(min_size).sum::<f64>() + gutters(gap, spanned.len());
    let mut weight_sum = 0.0;
    let mut target = 0.0_f64;
    for track in spanned {
        if weight(track) > 0.0
            && let Some(size) = contribution(track)
        {
            weight_sum += weight(track);
            target = target.max(size);
        }
    }
    if weight_sum == 0.0 || target <= current {
        return;
    }
    let shortfall = target - current;
    for (index, track) in item.span.clone().zip(spanned) {
        if weight(track) == 0.0 || contribution(track).is_none() {
            continue;
        }
        let share = shortfall * weight(track) / weight_sum;
        let growth = match (limits, track.max) {
            (true, Breadth::FitContent(Some(cap))) => share.min((cap - track.limit).max(0.0)),
            _ => share,
        };
        if growth > planned[index] {
            if planned[index] == 0.0 {
                touched.push(index);
            }
            planned[index] = growth;
        }
    }
}

fn maximize_tracks(tracks: &mut [TrackSize], room: f64) {
    let mut free = room - tracks.iter().map(|track| track.base).sum::<f64>();
    if free <= 0.0 {
        return;
    }
    let mut capacities: Vec<_> = tracks
        .iter()
        .filter_map(|track| (track.limit > track.base).then_some(track.limit - track.base))
        .collect();
    capacities.sort_unstable_by(f64::total_cmp);
    let mut share = 0.0;
    for (index, capacity) in capacities.iter().enumerate() {
        let count = (capacities.len() - index) as f64;
        let increase = free / count;
        if increase <= capacity - share {
            share += increase;
            break;
        }
        free -= (capacity - share) * count;
        share = *capacity;
    }
    for track in tracks {
        track.base = (track.base + share).min(track.limit);
    }
}

fn find_fraction(tracks: &[TrackSize], mut room: f64, flexible: &mut Vec<(f64, f64)>) -> f64 {
    flexible.clear();
    let mut factors = 0.0;
    for track in tracks {
        match track.flex() {
            Some(factor) if factor > 0.0 => {
                flexible.push((track.base, factor));
                factors += factor;
            }
            _ => room -= track.base,
        }
    }
    // Freeze tracks whose base is larger than their flex share first.
    flexible.sort_unstable_by(|(base_a, factor_a), (base_b, factor_b)| {
        (base_b / factor_b).total_cmp(&(base_a / factor_a))
    });
    for &(base, factor) in flexible.iter() {
        let fraction = room.max(0.0) / factors.max(1.0);
        if base <= fraction * factor {
            return fraction;
        }
        room -= base;
        factors -= factor;
    }
    0.0
}

fn apply_fraction(tracks: &mut [TrackSize], fraction: f64) {
    for track in tracks {
        if let Some(factor) = track.flex() {
            track.base = track.base.max(factor * fraction);
        }
    }
}
