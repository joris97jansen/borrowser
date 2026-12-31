use std::ops::Range;

use css::values::{
    AlignmentDistribution, AlignmentPosition, BaselineAlignment, ContentAlignment,
    OverflowAlignment,
};

use super::{
    FlexContainerMainAxisLayout, FlexCrossAxisAlignment, FlexFreeSpaceDistribution,
    FlexItemMainAxisInput, FlexMainAxis,
};
use crate::{AxisSizeConstraints, CssPx, SignedCssPx};

/// Flex factors scale the inner base. Fixed edges and margins consume space
/// on the line but do not participate in shrinking.
#[derive(Clone, Copy)]
pub(crate) struct MainItem {
    pub axis_input: FlexItemMainAxisInput,
    pub base: CssPx,
    pub edges: f64,
    pub constraints: AxisSizeConstraints,
}

impl MainItem {
    pub(super) fn unconstrained(axis_input: FlexItemMainAxisInput) -> Self {
        Self {
            base: axis_input.base_main_size(),
            axis_input,
            edges: 0.0,
            constraints: AxisSizeConstraints::NONE,
        }
    }

    fn outer(self, inner: f64) -> f64 {
        inner
            + self.edges
            + f64::from(self.axis_input.margin_start().get())
            + f64::from(self.axis_input.margin_end().get())
    }

    fn clamp(self, size: f64) -> f64 {
        let min = self.constraints.min().unwrap_or(CssPx::ZERO);
        let max = self
            .constraints
            .max()
            .map_or(f64::from(f32::MAX), |px| f64::from(px.get()));
        size.min(max).max(f64::from(min.get()))
    }

    fn hypothetical(self) -> f64 {
        self.clamp(f64::from(self.base.get()))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FlexLine {
    pub items: Range<usize>,
    pub outer_base: f64,
    pub initial_free: f64,
    pub remaining: f64,
    pub distribution: FlexFreeSpaceDistribution,
    pub cross_size: CssPx,
    pub cross_offset: SignedCssPx,
}

impl FlexLine {
    pub fn new(items: Range<usize>) -> Self {
        Self {
            items,
            outer_base: 0.0,
            initial_free: 0.0,
            remaining: 0.0,
            distribution: FlexFreeSpaceDistribution::NoItems,
            cross_size: CssPx::ZERO,
            cross_offset: SignedCssPx::ZERO,
        }
    }

    /// CSS Flexbox §9.7. Each iteration freezes at least one item. Keep sums
    /// and scaled factors in f64 so finite CSS inputs don't overflow the pass.
    pub fn flex(&mut self, items: &[MainItem], available: CssPx, gap: CssPx) -> Vec<CssPx> {
        let space = f64::from(available.get()) - gutters(gap, items.len());
        self.outer_base = items
            .iter()
            .map(|item| item.outer(f64::from(item.base.get())))
            .sum();
        let hypothetical: f64 = items
            .iter()
            .map(|item| item.outer(item.hypothetical()))
            .sum();
        let growing = hypothetical < space;
        let mut targets: Vec<_> = items
            .iter()
            .map(|item| {
                let base = f64::from(item.base.get());
                let hypothetical = item.hypothetical();
                let factor = f64::from(if growing {
                    item.axis_input.flex_grow()
                } else {
                    item.axis_input.flex_shrink()
                });
                let frozen = factor == 0.0
                    || if growing {
                        base > hypothetical
                    } else {
                        base < hypothetical
                    };
                Target {
                    used: if frozen { hypothetical } else { base },
                    preferred: base,
                    factor,
                    frozen,
                }
            })
            .collect();

        let remaining_space = |targets: &[Target]| -> f64 {
            space
                - items
                    .iter()
                    .zip(targets)
                    .map(|(item, target)| {
                        item.outer(if target.frozen {
                            target.used
                        } else {
                            f64::from(item.base.get())
                        })
                    })
                    .sum::<f64>()
        };
        let initial_free = remaining_space(&targets);
        self.initial_free = initial_free;
        self.distribution = match (
            items.is_empty(),
            hypothetical == space,
            growing,
            targets
                .iter()
                .zip(items)
                .any(|(target, item)| !target.frozen && (growing || item.base > CssPx::ZERO)),
        ) {
            (true, _, _, _) => FlexFreeSpaceDistribution::NoItems,
            (_, true, _, _) => FlexFreeSpaceDistribution::ExactFit,
            (_, _, true, true) => FlexFreeSpaceDistribution::PositiveGrow,
            (_, _, true, false) => FlexFreeSpaceDistribution::PositiveNoGrow,
            (_, _, false, true) => FlexFreeSpaceDistribution::NegativeShrink,
            (_, _, false, false) => FlexFreeSpaceDistribution::NegativeNoShrink,
        };

        while targets.iter().any(|target| !target.frozen) {
            let mut remaining = remaining_space(&targets);
            let active = items
                .iter()
                .zip(&targets)
                .filter(|(_, target)| !target.frozen);
            let factors: f64 = active.clone().map(|(_, target)| target.factor).sum();
            if factors < 1.0 {
                let partial = initial_free * factors;
                if partial.abs() < remaining.abs() {
                    remaining = partial;
                }
            }
            let weight = |item: &MainItem, target: &Target| {
                if growing {
                    target.factor
                } else {
                    target.factor * f64::from(item.base.get())
                }
            };
            let weight_sum: f64 = active.map(|(item, target)| weight(item, target)).sum();
            let mut violation = 0.0;
            for (item, target) in items
                .iter()
                .zip(&mut targets)
                .filter(|(_, target)| !target.frozen)
            {
                let delta = if weight_sum == 0.0 {
                    0.0
                } else if growing {
                    remaining * (weight(item, target) / weight_sum)
                } else {
                    -remaining.abs() * (weight(item, target) / weight_sum)
                };
                target.preferred = f64::from(item.base.get()) + delta;
                target.used = item.clamp(target.preferred);
                violation += target.used - target.preferred;
            }
            for target in targets.iter_mut().filter(|target| !target.frozen) {
                let adjustment = target.used - target.preferred;
                target.frozen = violation == 0.0
                    || (violation > 0.0 && adjustment > 0.0)
                    || (violation < 0.0 && adjustment < 0.0);
            }
        }

        // Keep the preferred size so sizing can report which constraint applied.
        targets
            .into_iter()
            .map(|target| CssPx::saturating(target.preferred as f32))
            .collect()
    }

    pub fn main_summary(
        &self,
        axis: FlexMainAxis,
        available: CssPx,
        gap: CssPx,
    ) -> FlexContainerMainAxisLayout {
        FlexContainerMainAxisLayout::new(
            axis,
            available,
            gap,
            SignedCssPx::saturating(self.outer_base as f32),
            SignedCssPx::saturating(self.initial_free as f32),
            self.distribution,
        )
    }
}

struct Target {
    used: f64,
    preferred: f64,
    factor: f64,
    frozen: bool,
}

pub(crate) fn collect_lines(items: &[MainItem], limit: Option<CssPx>, gap: CssPx) -> Vec<FlexLine> {
    let Some(limit) = limit else {
        return vec![FlexLine::new(0..items.len())];
    };
    let mut lines = Vec::new();
    let mut start = 0;
    let mut used = 0.0;
    let limit = f64::from(limit.get());
    for (index, item) in items.iter().enumerate() {
        let outer = item.outer(item.hypothetical());
        if index != start {
            if used > limit || used + f64::from(gap.get()) + outer > limit {
                lines.push(FlexLine::new(start..index));
                start = index;
                used = 0.0;
            } else {
                used += f64::from(gap.get());
            }
        }
        used += outer;
    }
    lines.push(FlexLine::new(start..items.len()));
    lines
}

pub(crate) fn natural_main_size(items: &[MainItem], gap: CssPx) -> CssPx {
    let outer: f64 = items
        .iter()
        .map(|item| item.outer(item.hypothetical()))
        .sum();
    CssPx::saturating((outer + gutters(gap, items.len())) as f32)
}

pub(crate) fn gutters(gap: CssPx, len: usize) -> f64 {
    f64::from(gap.get()) * len.saturating_sub(1) as f64
}

pub(crate) fn packing(
    alignment: ContentAlignment,
    free: f64,
    count: usize,
    reversed: bool,
    inline_axis: bool,
) -> (f64, f64) {
    use AlignmentDistribution::*;
    use AlignmentPosition::*;
    match alignment {
        ContentAlignment::Distribution(SpaceBetween) if free > 0.0 && count > 1 => {
            (0.0, free / (count - 1) as f64)
        }
        ContentAlignment::Distribution(SpaceBetween) => (
            positional_offset(
                FlexStart,
                Some(OverflowAlignment::Safe),
                free,
                reversed,
                inline_axis,
            ),
            0.0,
        ),
        ContentAlignment::Distribution(SpaceAround) if free > 0.0 && count > 0 => {
            (free / (2.0 * count as f64), free / count as f64)
        }
        ContentAlignment::Distribution(SpaceEvenly) if free > 0.0 && count > 0 => {
            (free / (count + 1) as f64, free / (count + 1) as f64)
        }
        ContentAlignment::Distribution(SpaceAround | SpaceEvenly) => (
            positional_offset(
                Center,
                Some(OverflowAlignment::Safe),
                free,
                reversed,
                inline_axis,
            ),
            0.0,
        ),
        ContentAlignment::Position(overflow, position) => (
            positional_offset(position, overflow, free, reversed, inline_axis),
            0.0,
        ),
        ContentAlignment::Baseline(baseline) => (
            positional_offset(
                baseline_fallback(baseline),
                Some(OverflowAlignment::Safe),
                free,
                reversed,
                inline_axis,
            ),
            0.0,
        ),
        _ => (0.0, 0.0),
    }
}

pub(crate) fn positional_offset(
    position: AlignmentPosition,
    overflow: Option<OverflowAlignment>,
    free: f64,
    reversed: bool,
    inline_axis: bool,
) -> f64 {
    if overflow == Some(OverflowAlignment::Safe) && free < 0.0 {
        return if reversed { free } else { 0.0 };
    }
    match positional_alignment(position, reversed, inline_axis) {
        FlexCrossAxisAlignment::Start | FlexCrossAxisAlignment::Stretch => 0.0,
        FlexCrossAxisAlignment::Center => free / 2.0,
        FlexCrossAxisAlignment::End => free,
    }
}

pub(crate) fn positional_alignment(
    position: AlignmentPosition,
    reversed: bool,
    inline_axis: bool,
) -> FlexCrossAxisAlignment {
    use AlignmentPosition::*;
    let end = match position {
        Center => return FlexCrossAxisAlignment::Center,
        Start | SelfStart | Left => reversed,
        End | SelfEnd => !reversed,
        Right => inline_axis != reversed,
        FlexStart => false,
        FlexEnd => true,
    };
    if end {
        FlexCrossAxisAlignment::End
    } else {
        FlexCrossAxisAlignment::Start
    }
}

pub(crate) fn baseline_fallback(baseline: BaselineAlignment) -> AlignmentPosition {
    match baseline {
        BaselineAlignment::First => AlignmentPosition::SelfStart,
        BaselineAlignment::Last => AlignmentPosition::SelfEnd,
    }
}

pub(crate) fn physical_offset(offset: f64, size: CssPx, extent: CssPx, reversed: bool) -> f64 {
    if reversed {
        f64::from(extent.get()) - offset - f64::from(size.get())
    } else {
        offset
    }
}
