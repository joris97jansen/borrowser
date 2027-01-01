//! Used column geometry and breaks for a single row of column fragmentainers.

use std::ops::Range;

use css::{
    ComputedStyle, ComputedValue, Length, LengthPercentage, PropertyId,
    values::{
        AdvancedLayoutValue, ColumnFill, ColumnRuleStyle, ComputedAdvancedLayoutValue, RuleColor,
    },
};

use crate::{CssPx, Rectangle, float::coordinate, fragmentation::ColumnBreak};

// The used count is capped independently of content-driven overflow columns.
const MAX_USED_COLUMNS: u32 = 1024;

pub(crate) struct ColumnRequest {
    count: Option<u32>,
    width: Option<Length>,
}

impl ColumnRequest {
    pub(crate) fn from_style(style: &ComputedStyle) -> Option<Self> {
        let AdvancedLayoutValue::ColumnCount(count) = computed(style, PropertyId::ColumnCount)
        else {
            unreachable!("typed column count")
        };
        let AdvancedLayoutValue::ColumnWidth(width) = computed(style, PropertyId::ColumnWidth)
        else {
            unreachable!("typed column width")
        };
        (count.is_some() || width.is_some()).then_some(Self { count, width })
    }

    pub(crate) fn resolve(self, style: &ComputedStyle, available: CssPx) -> ColumnGeometry {
        let AdvancedLayoutValue::Gap(gap) = computed(style, PropertyId::ColumnGap) else {
            unreachable!("typed column gap")
        };
        let available = f64::from(available.get());
        let gap = match gap {
            None => {
                let Length::Px(em) = style.font_size();
                f64::from(em)
            }
            Some(LengthPercentage::Length(Length::Px(px))) => f64::from(px),
            Some(LengthPercentage::Percentage(percent)) => {
                available * f64::from(percent.fraction())
            }
        };
        let gap = CssPx::saturating(gap as f32);
        let gap_px = f64::from(gap.get());
        let fitting_count = self.width.map_or(MAX_USED_COLUMNS, |Length::Px(width)| {
            ((available + gap_px) / (f64::from(width).max(1.0) + gap_px)).floor() as u32
        });
        let count = self
            .count
            .unwrap_or(MAX_USED_COLUMNS)
            .min(fitting_count)
            .clamp(1, MAX_USED_COLUMNS);
        let width = (available - gap_px * f64::from(count - 1)) / f64::from(count);
        ColumnGeometry {
            count: count as usize,
            width: CssPx::saturating(width as f32),
            gap,
        }
    }
}

fn computed(style: &ComputedStyle, property: PropertyId) -> ComputedAdvancedLayoutValue {
    let ComputedValue::AdvancedLayout(value) = style.get(property).value() else {
        unreachable!("multicol properties have advanced layout values")
    };
    value
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ColumnGeometry {
    pub count: usize,
    pub width: CssPx,
    pub gap: CssPx,
}

impl ColumnGeometry {
    pub(crate) fn inline_offset(self, index: usize) -> f64 {
        index as f64 * (f64::from(self.width.get()) + f64::from(self.gap.get()))
    }
}

pub(crate) fn fill(style: &ComputedStyle) -> ColumnFill {
    let AdvancedLayoutValue::ColumnFill(fill) = computed(style, PropertyId::ColumnFill) else {
        unreachable!("typed column fill")
    };
    fill
}

pub(crate) fn rule(style: &ComputedStyle) -> crate::fragmentation::ColumnRule {
    let AdvancedLayoutValue::ColumnRuleWidth(Length::Px(width)) =
        computed(style, PropertyId::ColumnRuleWidth)
    else {
        unreachable!("typed column rule width")
    };
    let AdvancedLayoutValue::ColumnRuleStyle(rule_style) =
        computed(style, PropertyId::ColumnRuleStyle)
    else {
        unreachable!("typed column rule style")
    };
    let AdvancedLayoutValue::ColumnRuleColor(color) = computed(style, PropertyId::ColumnRuleColor)
    else {
        unreachable!("typed column rule color")
    };
    crate::fragmentation::ColumnRule {
        width: CssPx::saturating(width),
        style: rule_style,
        color: match color {
            RuleColor::CurrentColor => style.color(),
            RuleColor::Color(color) => color,
        },
    }
}

#[derive(Debug)]
pub(crate) enum ColumnFlow {
    Blocks(Box<[usize]>),
    Lines,
}

#[derive(Debug)]
pub(crate) struct ColumnLayout {
    pub geometry: ColumnGeometry,
    pub height: f32,
    pub fill: ColumnFill,
    pub flow: ColumnFlow,
    pub columns: Vec<ColumnSlice>,
}

impl ColumnLayout {
    pub(crate) fn column_for_child(&self, child_index: usize) -> Option<usize> {
        match &self.flow {
            ColumnFlow::Lines => Some(0),
            ColumnFlow::Blocks(children) => {
                let unit = children.binary_search(&child_index).ok()?;
                Some(
                    self.columns
                        .partition_point(|column| column.units.end <= unit),
                )
            }
        }
    }

    pub(crate) fn column_rect(&self, content_rect: Rectangle, index: usize) -> Rectangle {
        Rectangle {
            x: coordinate(f64::from(content_rect.x) + self.geometry.inline_offset(index)),
            y: content_rect.y,
            width: self.geometry.width.get(),
            height: self.height,
        }
    }

    pub(crate) fn rule_before(
        &self,
        index: usize,
        rect: Rectangle,
        width: CssPx,
        style: ColumnRuleStyle,
    ) -> Option<Rectangle> {
        (index > 0
            && width != CssPx::ZERO
            && !matches!(style, ColumnRuleStyle::None | ColumnRuleStyle::Hidden))
        .then(|| Rectangle {
            x: coordinate(
                f64::from(rect.x)
                    - (f64::from(self.geometry.gap.get()) + f64::from(width.get())) / 2.0,
            ),
            width: width.get(),
            ..rect
        })
    }
}

/// A whole child border box or a single line, measured in the unbroken flow.
/// A forced break preserves the incoming block's start margin.
pub(crate) struct FlowUnit {
    pub top: f64,
    pub bottom: f64,
    pub forced_start_margin: Option<f64>,
}

#[derive(Debug)]
pub(crate) struct ColumnSlice {
    pub units: Range<usize>,
    pub flow_origin: f64,
    pub start: ColumnBreak,
}

pub(crate) fn columns(units: &[FlowUnit], limit: f64) -> impl Iterator<Item = ColumnSlice> + '_ {
    let mut next = 0;
    let mut origin = 0.0;
    let mut reason = ColumnBreak::Start;
    std::iter::from_fn(move || {
        let start = next;
        if start == units.len() {
            return None;
        }
        let flow_origin = origin;
        let start_reason = reason;
        // An oversized first unit is admitted whole, so every column makes progress.
        next += 1;
        while let Some(unit) = units.get(next) {
            if let Some(margin) = unit.forced_start_margin {
                origin = unit.top - margin;
                reason = ColumnBreak::Forced;
                break;
            }
            if unit.bottom - flow_origin > limit {
                origin = unit.top;
                reason = ColumnBreak::Capacity;
                break;
            }
            next += 1;
        }
        Some(ColumnSlice {
            units: start..next,
            flow_origin,
            start: start_reason,
        })
    })
}

pub(crate) fn preferred_height(units: &[FlowUnit], count: usize, fill: ColumnFill) -> f32 {
    let mut forced_count = 0;
    let mut height = 0.0_f64;
    for slice in columns(units, f64::INFINITY) {
        forced_count += 1;
        height = height.max(occupied_height(units, &slice));
    }
    let rounded = CssPx::saturating(height as f32).get();
    let natural = if f64::from(rounded) < height {
        rounded.next_up().min(f32::MAX)
    } else {
        rounded
    };
    if fill == ColumnFill::Auto || count == 1 || units.is_empty() {
        return natural;
    }
    let target = count.max(forced_count);
    // Nonnegative finite f32 bit patterns are ordered by value. Keep a
    // fitting upper bound and probe at most 31 times. For overlapping blocks,
    // a larger height can split at an earlier flow coordinate, so this search
    // need not find the global minimum.
    let mut low = 0;
    let mut high = natural.to_bits();
    while low < high {
        let mid = low + (high - low) / 2;
        let limit = f64::from(f32::from_bits(mid));
        let fits = columns(units, limit)
            .enumerate()
            .all(|(index, slice)| index < target && occupied_height(units, &slice) <= limit);
        if fits {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    f32::from_bits(low)
}

fn occupied_height(units: &[FlowUnit], slice: &ColumnSlice) -> f64 {
    let bottom = units[slice.units.clone()]
        .iter()
        .map(|unit| unit.bottom)
        .fold(slice.flow_origin, f64::max);
    bottom - slice.flow_origin
}
