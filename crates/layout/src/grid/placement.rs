use std::{
    collections::{BTreeMap, HashMap},
    ops::{Bound, Range},
};

use css::values::{GridAxis, GridLine};
use css::{ComputedStyle, PropertyId};

use super::{GridItem, GridValue, PlacementPhase, computed, item_source};
use crate::LayoutBox;

// CSS Grid §5.4 permits clamping overly large grids. Keep coordinates signed
// so creating tracks on the start side never shifts an already-resolved line.
const FIRST_LINE: i32 = -10_000;
const LAST_LINE: i32 = 10_000;

enum AxisPlacement {
    Definite(Range<i32>),
    Auto(i32),
}

impl AxisPlacement {
    fn resolve(style: Option<&ComputedStyle>, axis: GridAxis, explicit_end: i32) -> Self {
        let (start, end) = match axis {
            GridAxis::Row => (PropertyId::GridRowStart, PropertyId::GridRowEnd),
            GridAxis::Column => (PropertyId::GridColumnStart, PropertyId::GridColumnEnd),
        };
        let GridValue::GridLine(start) = computed(style, start) else {
            unreachable!("grid start line is typed");
        };
        let GridValue::GridLine(end) = computed(style, end) else {
            unreachable!("grid end line is typed");
        };

        // Resolve signed CSS indices against the explicit grid before any
        // implicit growth. Widen before combining an index and a span.
        let line = |value: &GridLine| match value {
            GridLine::Line { index, name: None } if *index > 0 => Some(i64::from(*index) - 1),
            GridLine::Line { index, name: None } if *index < 0 => {
                Some(i64::from(explicit_end) + i64::from(*index) + 1)
            }
            _ => None,
        };
        let span = |value: &GridLine| match value {
            GridLine::Span { count, name: None } => Some(i64::from(*count)),
            GridLine::Span { name: Some(_), .. } => Some(1),
            _ => None,
        };

        let (low, high) = match (line(&start), line(&end)) {
            (Some(start), Some(end)) if start != end => (start.min(end), start.max(end)),
            (Some(start), _) => (start, start + span(&end).unwrap_or(1)),
            (None, Some(end)) => (end - span(&start).unwrap_or(1), end),
            (None, None) => {
                let span = span(&start).or_else(|| span(&end)).unwrap_or(1);
                return Self::Auto(span.min(i64::from(LAST_LINE - FIRST_LINE)) as i32);
            }
        };
        let low = low.clamp(i64::from(FIRST_LINE), i64::from(LAST_LINE - 1)) as i32;
        let high = high.clamp(i64::from(low + 1), i64::from(LAST_LINE)) as i32;
        Self::Definite(low..high)
    }
}

struct PendingItem {
    source_index: usize,
    order: i32,
    major: AxisPlacement,
    minor: AxisPlacement,
    placed: Option<GridItem>,
}

impl PendingItem {
    fn collect(
        source_index: usize,
        child: &LayoutBox<'_, '_>,
        axis: GridAxis,
        major_end: i32,
        minor_end: i32,
    ) -> Self {
        let source = item_source(child);
        let style = (!source.is_anonymous()).then_some(source.style);
        let GridValue::Order(order) = computed(style, PropertyId::Order) else {
            unreachable!("order is typed");
        };
        let cross_axis = match axis {
            GridAxis::Row => GridAxis::Column,
            GridAxis::Column => GridAxis::Row,
        };
        Self {
            source_index,
            order,
            major: AxisPlacement::resolve(style, axis, major_end),
            minor: AxisPlacement::resolve(style, cross_axis, minor_end),
            placed: None,
        }
    }

    fn place(
        &mut self,
        axis: GridAxis,
        major: Range<i32>,
        minor: Range<i32>,
        phase: PlacementPhase,
    ) {
        let (rows, columns) = match axis {
            GridAxis::Row => (major, minor),
            GridAxis::Column => (minor, major),
        };
        self.placed = Some(GridItem {
            source_index: self.source_index,
            order: self.order,
            rows,
            columns,
            placement: phase,
        });
    }
}

pub(super) fn place_items(
    children: &[LayoutBox<'_, '_>],
    axis: GridAxis,
    rows: &mut Range<i32>,
    columns: &mut Range<i32>,
) -> Vec<GridItem> {
    let (major_bounds, minor_bounds) = match axis {
        GridAxis::Row => (rows, columns),
        GridAxis::Column => (columns, rows),
    };
    let mut items: Vec<_> = children
        .iter()
        .enumerate()
        .filter(|(_, child)| child.flow_participation().contributes_to_parent_flow())
        .map(|(index, child)| {
            PendingItem::collect(index, child, axis, major_bounds.end, minor_bounds.end)
        })
        .collect();
    items.sort_unstable_by_key(|item| (item.order, item.source_index));

    // Establish the starting lines before the placement passes. The grid
    // can subsequently grow only towards the end of either axis.
    for item in &items {
        include_definite(major_bounds, &item.major);
        include_definite(minor_bounds, &item.minor);
    }

    let needs_occupancy = items.iter().any(|item| {
        matches!(item.major, AxisPlacement::Auto(_)) || matches!(item.minor, AxisPlacement::Auto(_))
    });
    let mut occupied = Occupancy {
        minor_origin: minor_bounds.start,
        bands: BTreeMap::new(),
    };
    for item in &mut items {
        if let (AxisPlacement::Definite(major), AxisPlacement::Definite(minor)) =
            (&item.major, &item.minor)
        {
            if needs_occupancy {
                occupied.mark(major.clone(), minor.clone());
            }
            item.place(axis, major.clone(), minor.clone(), PlacementPhase::Explicit);
        }
    }

    // Items locked to the flow axis can extend the cross axis before its
    // width becomes fixed for the final placement pass.
    let mut locked_cursors = HashMap::new();
    for item in &mut items {
        if let (AxisPlacement::Definite(major), AxisPlacement::Auto(span)) =
            (&item.major, &item.minor)
        {
            let start = *locked_cursors
                .get(&major.start)
                .unwrap_or(&minor_bounds.start);
            let minor = occupied
                .find_minor(major.clone(), start, *span, LAST_LINE - 1)
                .unwrap_or(LAST_LINE - 1..LAST_LINE);
            locked_cursors.insert(major.start, minor.end);
            minor_bounds.end = minor_bounds.end.max(minor.end);
            occupied.mark(major.clone(), minor.clone());
            item.place(axis, major.clone(), minor, PlacementPhase::LockedFlowAxis);
        }
    }

    for item in &items {
        if let AxisPlacement::Auto(span) = item.minor
            && item.placed.is_none()
        {
            minor_bounds.end = minor_bounds
                .end
                .max((minor_bounds.start + span).min(LAST_LINE));
        }
    }

    let mut cursor = (major_bounds.start, minor_bounds.start);
    for item in &mut items {
        let AxisPlacement::Auto(major_span) = item.major else {
            continue;
        };
        let (major, minor, phase) = match &item.minor {
            AxisPlacement::Definite(minor) => {
                if minor.start < cursor.1 {
                    cursor.0 += 1;
                }
                let mut start = cursor.0.min(LAST_LINE - 1);
                let major = loop {
                    let major = start..(start + major_span).min(LAST_LINE);
                    let Some(conflict) = occupied.last_major_conflict(major.clone(), minor.clone())
                    else {
                        break major;
                    };
                    if conflict == LAST_LINE - 1 {
                        break LAST_LINE - 1..LAST_LINE;
                    }
                    start = conflict + 1;
                };
                (major, minor.clone(), PlacementPhase::LockedCrossAxis)
            }
            AxisPlacement::Auto(minor_span) => {
                let span = (*minor_span).min(minor_bounds.end - minor_bounds.start);
                let (major, minor) = loop {
                    let major = cursor.0..(cursor.0 + major_span).min(LAST_LINE);
                    if let Some(minor) =
                        occupied.find_minor(major.clone(), cursor.1, span, minor_bounds.end - span)
                    {
                        break (major, minor);
                    }
                    if cursor.0 == LAST_LINE - 1 {
                        break (major, minor_bounds.start..minor_bounds.start + span);
                    }
                    let next_row = if cursor.1 == minor_bounds.start {
                        // Until the first occupied band leaves the candidate's
                        // span, advancing rows can only add occupied columns.
                        occupied.next_major_band(cursor.0).min(LAST_LINE - 1)
                    } else {
                        cursor.0 + 1
                    };
                    cursor = (next_row, minor_bounds.start);
                };
                (major, minor, PlacementPhase::Automatic)
            }
        };

        cursor = (major.start, minor.start);
        major_bounds.end = major_bounds.end.max(major.end);
        occupied.mark(major.clone(), minor.clone());
        item.place(axis, major, minor, phase);
    }

    items
        .into_iter()
        .map(|item| {
            item.placed
                .expect("each grid item goes through one placement phase")
        })
        .collect()
}

fn include_definite(bounds: &mut Range<i32>, placement: &AxisPlacement) {
    if let AxisPlacement::Definite(range) = placement {
        bounds.start = bounds.start.min(range.start);
        bounds.end = bounds.end.max(range.end);
    }
}

/// Each major-axis band shares a minor-axis bitset across adjacent tracks.
/// Insert boundaries only where a placement can change occupancy. A band
/// never needs more bits than the supported width of the Grid.
struct Occupancy {
    minor_origin: i32,
    bands: BTreeMap<i32, Vec<u64>>,
}

impl Occupancy {
    fn mark(&mut self, major: Range<i32>, minor: Range<i32>) {
        self.split_band_at(major.start);
        self.split_band_at(major.end);

        let start = (minor.start - self.minor_origin) as usize;
        let end = (minor.end - self.minor_origin) as usize;
        let first = start / 64;
        let last = (end - 1) / 64;
        for (_, words) in self.bands.range_mut(major) {
            if words.len() <= last {
                words.resize(last + 1, 0);
            }
            words[first] |= cell_mask(first, start..end);
            if first != last {
                words[first + 1..last].fill(u64::MAX);
                words[last] |= cell_mask(last, start..end);
            }
        }
    }

    fn split_band_at(&mut self, line: i32) {
        if !self.bands.contains_key(&line) {
            let words = self
                .bands
                .range(..line)
                .next_back()
                .map_or_else(Vec::new, |(_, words)| words.clone());
            self.bands.insert(line, words);
        }
    }

    fn next_major_band(&self, start: i32) -> i32 {
        self.bands
            .range((Bound::Excluded(start), Bound::Unbounded))
            .next()
            .map_or(LAST_LINE, |(&line, _)| line)
    }

    fn intersecting_bands(
        &self,
        major: Range<i32>,
    ) -> impl DoubleEndedIterator<Item = (&i32, &Vec<u64>)> {
        let start = self
            .bands
            .range(..=major.start)
            .next_back()
            .map_or(major.start, |(&line, _)| line);
        self.bands.range(start..major.end)
    }

    fn find_minor(
        &self,
        major: Range<i32>,
        mut start: i32,
        span: i32,
        last_start: i32,
    ) -> Option<Range<i32>> {
        while start <= last_start {
            let minor = start..(start + span).min(LAST_LINE);
            let next_start = self
                .intersecting_bands(major.clone())
                .filter_map(|(_, words)| {
                    let conflict = self.last_minor_conflict(words, minor.clone())?;
                    Some(self.minor_origin + end_of_occupied_run(words, conflict) as i32)
                })
                .max();
            match next_start {
                Some(track) => start = track,
                None => return Some(minor),
            }
        }
        None
    }

    fn last_major_conflict(&self, major: Range<i32>, minor: Range<i32>) -> Option<i32> {
        let mut end = major.end;
        for (&line, words) in self.intersecting_bands(major).rev() {
            if self.last_minor_conflict(words, minor.clone()).is_some() {
                return Some(end - 1);
            }
            end = line;
        }
        None
    }

    fn last_minor_conflict(&self, words: &[u64], minor: Range<i32>) -> Option<usize> {
        let start = (minor.start - self.minor_origin) as usize;
        let end = (minor.end - self.minor_origin) as usize;
        words
            .iter()
            .enumerate()
            .take(end.div_ceil(64))
            .skip(start / 64)
            .rev()
            .find_map(|(index, word)| {
                let bits = word & cell_mask(index, start..end);
                (bits != 0).then(|| index * 64 + (63 - bits.leading_zeros()) as usize)
            })
    }
}

/// Return the first free track after an occupied track in one band's bitset.
fn end_of_occupied_run(words: &[u64], occupied: usize) -> usize {
    let index = occupied / 64;
    let free = !words[index] & (u64::MAX << (occupied % 64));
    if free != 0 {
        return index * 64 + free.trailing_zeros() as usize;
    }
    for (index, word) in words.iter().enumerate().skip(index + 1) {
        if *word != u64::MAX {
            return index * 64 + word.trailing_ones() as usize;
        }
    }
    words.len() * 64
}

/// Bits belonging to the half-open cell range, in the requested word.
fn cell_mask(word: usize, cells: Range<usize>) -> u64 {
    let base = word * 64;
    let start = cells.start.saturating_sub(base);
    let end = (cells.end - base).min(64);
    (u64::MAX << start) & (u64::MAX >> (64 - end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_overlapping_spans_share_occupancy_and_skip_saturated_bands() {
        let mut occupied = Occupancy {
            minor_origin: FIRST_LINE,
            bands: BTreeMap::new(),
        };
        let axis = FIRST_LINE..LAST_LINE;
        for _ in 0..1_000 {
            occupied.mark(axis.clone(), axis.clone());
        }
        assert_eq!(occupied.bands.len(), 2);
        assert!(
            occupied
                .find_minor(FIRST_LINE..FIRST_LINE + 1, FIRST_LINE, 1, LAST_LINE - 1)
                .is_none()
        );
        assert_eq!(occupied.next_major_band(FIRST_LINE), LAST_LINE);
        assert_eq!(
            occupied.last_major_conflict(axis.clone(), axis),
            Some(LAST_LINE - 1)
        );
    }

    #[test]
    fn band_splits_preserve_earlier_occupancy_and_skip_across_words() {
        let mut occupied = Occupancy {
            minor_origin: -5,
            bands: BTreeMap::new(),
        };
        occupied.mark(0..10, -5..130);
        occupied.mark(1..9, 130..160);

        assert_eq!(occupied.find_minor(0..1, -5, 1, 170), Some(130..131));
        assert_eq!(occupied.find_minor(0..2, -5, 1, 170), Some(160..161));
        assert_eq!(occupied.find_minor(9..10, -5, 1, 170), Some(130..131));
        assert_eq!(occupied.find_minor(10..11, -5, 1, 170), Some(-5..-4));
        assert_eq!(occupied.last_major_conflict(0..10, 130..131), Some(8));
    }
}
