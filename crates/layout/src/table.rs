//! Slot assignment for the generated table formatting tree.

use std::ops::Range;

use css::{
    ComputedValue, Length, LengthPercentage, PropertyId,
    values::{CaptionSide, ComputedAdvancedLayoutValue, TableLayout as Algorithm},
};
use html::Node;

use crate::{DisplayBoxBehavior::Table, LayoutBox, TableBoxKind as Part};

const MAX_COLUMNS: usize = 4096;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PartIndex {
    pub(crate) outer: usize,
    pub(crate) inner: Option<usize>,
}

impl PartIndex {
    fn direct(outer: usize) -> Self {
        Self { outer, inner: None }
    }

    pub(crate) fn get<'a, 's, 'd>(&self, grid: &'a LayoutBox<'s, 'd>) -> &'a LayoutBox<'s, 'd> {
        let part = &grid.children[self.outer];
        self.inner.map_or(part, |inner| &part.children[inner])
    }

    pub(crate) fn get_mut<'a, 's, 'd>(
        &self,
        grid: &'a mut LayoutBox<'s, 'd>,
    ) -> &'a mut LayoutBox<'s, 'd> {
        let part = &mut grid.children[self.outer];
        match self.inner {
            Some(inner) => &mut part.children[inner],
            None => part,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Cell {
    pub(crate) child: usize,
    pub(crate) columns: Range<usize>,
    pub(crate) row_end: usize,
}

#[derive(Debug)]
pub(crate) struct Row {
    pub(crate) part: PartIndex,
    pub(crate) cells: Vec<Cell>,
}

#[derive(Debug)]
pub(crate) struct RowGroup {
    pub(crate) child: usize,
    pub(crate) rows: Range<usize>,
}

#[derive(Debug)]
pub(crate) struct ColumnBox {
    pub(crate) part: PartIndex,
    pub(crate) columns: Range<usize>,
}

#[derive(Debug, Default)]
pub(crate) struct Slots {
    pub(crate) rows: Vec<Row>,
    pub(crate) row_groups: Vec<RowGroup>,
    pub(crate) columns: Vec<ColumnBox>,
    pub(crate) hints: Vec<Option<LengthPercentage>>,
}

impl Slots {
    pub(crate) fn collect(grid: &LayoutBox<'_, '_>) -> Self {
        let mut slots = Self::default();
        for (outer, child) in grid.children.iter().enumerate() {
            match child.display_behavior() {
                Table(Part::Column) => slots.add_column(
                    PartIndex::direct(outer),
                    column_span(child),
                    child.style.width(),
                ),
                Table(Part::ColumnGroup) => slots.add_column_group(outer, child),
                _ => {}
            }
        }

        let first = |role| {
            grid.children
                .iter()
                .position(|child| child.display_behavior() == Table(role))
        };
        let header = first(Part::HeaderGroup);
        let footer = first(Part::FooterGroup);
        let body = (0..grid.children.len())
            .filter(|&index| Some(index) != header && Some(index) != footer);
        let mut occupied_until = Vec::new();
        let mut order = header.into_iter().chain(body).chain(footer).peekable();
        while let Some(outer) = order.next() {
            let child = &grid.children[outer];
            match child.display_behavior() {
                Table(Part::Row) => {
                    let start = slots.rows.len();
                    slots.push_row(PartIndex::direct(outer));
                    while let Some(next) = order.next_if(|&index| {
                        grid.children[index].display_behavior() == Table(Part::Row)
                    }) {
                        slots.push_row(PartIndex::direct(next));
                    }
                    slots.place_cells(grid, start, &mut occupied_until);
                }
                Table(Part::HeaderGroup | Part::RowGroup | Part::FooterGroup) => {
                    let start = slots.rows.len();
                    for inner in 0..child.children.len() {
                        slots.push_row(PartIndex {
                            outer,
                            inner: Some(inner),
                        });
                    }
                    slots.place_cells(grid, start, &mut occupied_until);
                    slots.row_groups.push(RowGroup {
                        child: outer,
                        rows: start..slots.rows.len(),
                    });
                }
                _ => {}
            }
        }
        if slots.hints.len() < occupied_until.len() {
            slots.hints.resize(occupied_until.len(), None);
        }
        slots
    }

    fn push_row(&mut self, part: PartIndex) {
        self.rows.push(Row {
            part,
            cells: Vec::new(),
        });
    }

    fn place_cells(&mut self, grid: &LayoutBox<'_, '_>, start: usize, occupied: &mut Vec<usize>) {
        // Occupation expires at the exclusive ending row. Row spans are
        // bounded by their group, so even reused slots are free at its start.
        let end = self.rows.len();
        for (index, row) in self.rows.iter_mut().enumerate().skip(start) {
            let mut cursor = 0;
            for (child, cell) in row.part.get(grid).children.iter().enumerate() {
                let colspan = cell_span(cell, "colspan", 1000).max(1);
                let rowspan = cell_span(cell, "rowspan", 65_534);
                let row_end = if rowspan == 0 {
                    end
                } else {
                    end.min(index + rowspan)
                };
                let columns = reserve_slots(occupied, cursor, colspan, index, row_end);
                cursor = columns.end;
                row.cells.push(Cell {
                    child,
                    columns,
                    row_end,
                });
            }
        }
    }

    fn add_column(&mut self, part: PartIndex, span: usize, width: Option<LengthPercentage>) {
        let start = self.hints.len();
        self.hints.resize((start + span).min(MAX_COLUMNS), width);
        self.columns.push(ColumnBox {
            part,
            columns: start..self.hints.len(),
        });
    }

    fn add_column_group(&mut self, outer: usize, group: &LayoutBox<'_, '_>) {
        let part = PartIndex::direct(outer);
        let start = self.hints.len();
        let hint = group.style.width();
        if group.children.is_empty() {
            self.add_column(part, column_span(group), hint);
            return;
        }
        for (inner, column) in group.children.iter().enumerate() {
            self.add_column(
                PartIndex {
                    outer,
                    inner: Some(inner),
                },
                column_span(column),
                column.style.width().or(hint),
            );
        }
        self.columns.push(ColumnBox {
            part,
            columns: start..self.hints.len(),
        });
    }

    pub(crate) fn cells<'a, 's, 'd>(
        &'a self,
        grid: &'a LayoutBox<'s, 'd>,
    ) -> impl Iterator<Item = (&'a Cell, &'a LayoutBox<'s, 'd>)> {
        self.rows.iter().flat_map(|row| {
            let children = &row.part.get(grid).children;
            row.cells.iter().map(|cell| (cell, &children[cell.child]))
        })
    }
}

fn reserve_slots(
    occupied: &mut Vec<usize>,
    mut start: usize,
    span: usize,
    row: usize,
    row_end: usize,
) -> Range<usize> {
    let mut end = (start + span).min(MAX_COLUMNS);
    while let Some(blocked) = occupied[..end.min(occupied.len())]
        .get(start..)
        .and_then(|columns| columns.iter().position(|&until| until > row))
    {
        start += blocked + 1;
        end = (start + span).min(MAX_COLUMNS);
    }
    if end > occupied.len() {
        occupied.resize(end, 0);
    }
    occupied[start..end].fill(row_end);
    start..end
}

fn column_span(column: &LayoutBox<'_, '_>) -> usize {
    span_attribute(column, &["col", "colgroup"], "span", 1000).max(1)
}

fn cell_span(cell: &LayoutBox<'_, '_>, attr: &str, max: usize) -> usize {
    span_attribute(cell, &["td", "th"], attr, max)
}

fn span_attribute(box_: &LayoutBox<'_, '_>, tags: &[&str], attr: &str, max: usize) -> usize {
    let Some(Node::Element { element }) = box_.source_node().map(|source| source.node) else {
        return 1;
    };
    if !tags.iter().any(|tag| element.expanded_name().is_html(tag)) {
        return 1;
    }
    let Some(value) = crate::inline::get_attr(box_.node.node, attr) else {
        return 1;
    };
    let value = value.trim_start_matches(crate::text::is_html_ascii_whitespace);
    let negative = value.starts_with('-');
    let digits = value
        .strip_prefix(['+', '-'])
        .unwrap_or(value)
        .bytes()
        .take_while(u8::is_ascii_digit);
    let mut digits = digits.peekable();
    if digits.peek().is_none() {
        return 1;
    }
    let value = digits.fold(0, |value, digit| {
        (value * 10 + usize::from(digit - b'0')).min(max)
    });
    if negative && value != 0 { 1 } else { value }
}

pub(crate) fn grid_for_wrapper<'a, 's, 'd>(
    node: &'a LayoutBox<'s, 'd>,
) -> Option<&'a LayoutBox<'s, 'd>> {
    (node.display_behavior() == Table(Part::Wrapper)).then(|| split_wrapper(&node.children).0)
}

pub(crate) fn split_wrapper<'a, 's, 'd>(
    children: &'a [LayoutBox<'s, 'd>],
) -> (&'a LayoutBox<'s, 'd>, &'a [LayoutBox<'s, 'd>]) {
    children.split_last().expect("a table wrapper has a grid")
}

pub(crate) fn algorithm(grid: &LayoutBox<'_, '_>, has_width: bool) -> Algorithm {
    match computed(grid, PropertyId::TableLayout) {
        Some(ComputedAdvancedLayoutValue::TableLayout(Algorithm::Fixed)) if has_width => {
            Algorithm::Fixed
        }
        _ => Algorithm::Auto,
    }
}

pub(crate) fn spacing(grid: &LayoutBox<'_, '_>) -> [f64; 2] {
    match computed(grid, PropertyId::BorderSpacing) {
        Some(ComputedAdvancedLayoutValue::BorderSpacing(spacing)) => {
            spacing.map(|Length::Px(px)| f64::from(px))
        }
        _ => [0.0; 2],
    }
}

pub(crate) fn caption_side(caption: &LayoutBox<'_, '_>) -> CaptionSide {
    match computed(caption, PropertyId::CaptionSide) {
        Some(ComputedAdvancedLayoutValue::CaptionSide(side)) => side,
        _ => CaptionSide::Top,
    }
}

fn computed(box_: &LayoutBox<'_, '_>, property: PropertyId) -> Option<ComputedAdvancedLayoutValue> {
    match box_.style.get(property).value() {
        ComputedValue::AdvancedLayout(value) => Some(value),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ColumnWidth {
    pub(crate) min: f64,
    pub(crate) preferred: f64,
    pub(crate) used: f64,
}

#[derive(Debug)]
pub(crate) struct TableLayout {
    pub(crate) algorithm: Algorithm,
    pub(crate) spacing: [f64; 2],
    pub(crate) slots: Slots,
    pub(crate) columns: Vec<ColumnWidth>,
    pub(crate) rows: Vec<f64>,
}

// Keep dimensions local until projecting their coordinates into flow.
pub(crate) struct TrackGeometry {
    tracks: Vec<(f64, f64)>,
    extent: f64,
    gap: f64,
}

impl TrackGeometry {
    pub(crate) fn new(sizes: impl Iterator<Item = f64>, gap: f64) -> Self {
        let mut cursor = gap;
        let tracks: Vec<_> = sizes
            .map(|size| {
                let start = cursor;
                cursor += size + gap;
                (start, size)
            })
            .collect();
        Self {
            extent: if tracks.is_empty() { 0.0 } else { cursor },
            tracks,
            gap,
        }
    }

    pub(crate) fn extent(&self) -> f64 {
        self.extent
    }

    pub(crate) fn area(&self, range: Range<usize>) -> (f64, f64) {
        let start = self
            .tracks
            .get(range.start)
            .map_or(self.extent, |&(start, _)| start);
        let width = if range.is_empty() {
            0.0
        } else {
            // Sum local lengths so that a large preceding track cannot erase
            // the width of a small cell when projecting the final rectangle.
            let gaps = (range.len() - 1) as f64 * self.gap;
            self.tracks[range]
                .iter()
                .map(|&(_, size)| size)
                .sum::<f64>()
                + gaps
        };
        (start, width)
    }

    pub(crate) fn tracks(&self) -> Range<usize> {
        0..self.tracks.len()
    }
}
