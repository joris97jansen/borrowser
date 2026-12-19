use crate::{AvailableSize, CssPx};
use css::BoxMetrics;

// Bound each component before any f32 addition, including the early flow
// margin calculation and the separate measurement and replay token paths.
pub(crate) const LIMIT: f32 = 18_446_744_073_709_551_616.0;

pub(crate) fn image_metrics(mut metrics: BoxMetrics) -> BoxMetrics {
    for value in [
        &mut metrics.margin_top,
        &mut metrics.margin_right,
        &mut metrics.margin_bottom,
        &mut metrics.margin_left,
    ] {
        *value = value.clamp(-LIMIT, LIMIT);
    }
    for value in [
        &mut metrics.padding_top,
        &mut metrics.padding_right,
        &mut metrics.padding_bottom,
        &mut metrics.padding_left,
        &mut metrics.border_top,
        &mut metrics.border_right,
        &mut metrics.border_bottom,
        &mut metrics.border_left,
    ] {
        *value = value.clamp(0.0, LIMIT);
    }
    metrics
}

// Even f64 can lose a small margin before two large terms cancel. Grow a
// floating-point expansion with FastTwoSum, keeping each rounding residual
// for the next term. At most seven finite f32 inputs need 21 pairwise sums.
fn image_extent<const N: usize>(terms: [f32; N]) -> f32 {
    let mut parts = [0.0_f64; N];
    for (i, term) in terms.into_iter().enumerate() {
        let mut high = f64::from(term);
        for low in &mut parts[..i] {
            if low.abs() > high.abs() {
                std::mem::swap(low, &mut high);
            }
            let sum = high + *low;
            *low -= sum - high;
            high = sum;
        }
        parts[i] = high;
    }
    parts.into_iter().sum::<f64>().max(0.0) as f32
}

pub(crate) fn image_available_width(offered: CssPx, edges: BoxMetrics) -> CssPx {
    let width = image_extent([
        offered.get(),
        -edges.margin_left,
        -edges.margin_right,
        -edges.border_left,
        -edges.padding_left,
        -edges.padding_right,
        -edges.border_right,
    ]);
    CssPx::new(width).expect("finite space and bounded image metrics")
}

pub(crate) fn image_outer_size(border: f32, start: f32, end: f32) -> f32 {
    image_extent([border, start, end])
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Range {
    pub bounded: bool,
    pub unavailable: bool,
}

impl Range {
    pub fn include(&mut self, other: Self) {
        self.bounded |= other.bounded;
        self.unavailable |= other.unavailable;
    }

    pub fn component(&mut self, value: f64) -> Option<CssPx> {
        if !value.is_finite() || value < 0.0 || (value > 0.0 && value as f32 == 0.0) {
            self.unavailable = true;
            return None;
        }
        self.bounded |= value > f64::from(LIMIT);
        CssPx::new(value.min(f64::from(LIMIT)) as f32)
    }

    pub fn percentage(
        &mut self,
        percentage: crate::Percentage,
        basis: AvailableSize,
    ) -> Option<CssPx> {
        basis.definite_value().map(|basis| {
            // Both operands are finite, nonnegative f32 values, so their f64
            // product is finite. Underflow records range loss but still gives
            // a definite zero, including when this percentage is a maximum.
            let product = f64::from(percentage.fraction()) * f64::from(basis.get());
            self.component(product).unwrap_or(CssPx::ZERO)
        })
    }
}
