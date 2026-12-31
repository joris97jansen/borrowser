//! Exact local accumulation of finite CSS-pixel advances.

use super::geometry::InlineEdge;

// Every finite f32 is an integer multiple of 2^-149 px. Keep that integer
// in signed base-2^32 digits, least significant first. A single input uses
// at most 277 bits. Eleven digits also cover a 64-bit token count, ascent
// and descent per line, insets and translations without growing storage.
#[derive(Clone, Copy, Default)]
pub(super) struct Progress([i32; 11]);

impl Progress {
    pub(super) fn plus(mut self, value: f32) -> Self {
        let bits = value.to_bits();
        let exponent = (bits >> 23) & 0xff;
        let fraction = bits & 0x7f_ffff;
        // Subnormals have no implicit leading bit and share the scale of
        // the smallest normal. The largest shifted significand uses 55 bits.
        let significand = fraction | (u32::from(exponent != 0) << 23);
        let shift = exponent.saturating_sub(1) as usize;
        let mut carry = i64::from(significand) << (shift % 32);
        if value.is_sign_negative() {
            carry = -carry;
        }
        for digit in &mut self.0[shift / 32..] {
            carry += i64::from(*digit);
            *digit = carry as i32;
            // Subtract the signed low digit before carrying the exact rest.
            carry = (carry - i64::from(*digit)) >> 32;
            if carry == 0 {
                break;
            }
        }
        debug_assert_eq!(carry, 0);
        self
    }

    // Lower digits together have magnitude less than one unit of the
    // highest nonzero digit, so that digit determines the sign.
    fn sign(digits: &[i32]) -> i32 {
        digits
            .iter()
            .rev()
            .copied()
            .find(|&digit| digit != 0)
            .unwrap_or(0)
            .signum()
    }

    pub(super) fn px(self) -> f32 {
        self.scaled_px(0)
    }

    pub(super) fn half_px(self) -> f32 {
        self.scaled_px(1)
    }

    fn scaled_px(self, extra_shift: u64) -> f32 {
        let Some(high) = self.0.iter().rposition(|&digit| digit != 0) else {
            return 0.0;
        };
        let low = high.saturating_sub(1);
        let mut head = i128::from(self.0[high]);
        if high != 0 {
            head = (head << 32) + i128::from(self.0[low]);
        }

        // When a tail exists the head spans at least 32 bits. Every f32
        // midpoint is then an integer in head units. The tail can only
        // break a tie, so encode its sign as an extra bit. An exact tie
        // retains round-to-nearest-even.
        let sticky = Self::sign(&self.0[..low]);
        let rounded = (2 * head + i128::from(sticky)) as f32;
        // Each low digit skipped scales by 2^32. The extra bit halves
        // the 2^-149 unit. Use an exact normal binary64 power of two so
        // even the smallest subnormal pixel survives rescaling.
        let scale = f64::from_bits((1023 - 150 - extra_shift + 32 * low as u64) << 52);
        ((f64::from(rounded) * scale) as f32).clamp(-f32::MAX, f32::MAX)
    }

    pub(super) fn px_f64(self) -> f64 {
        // The float band uses f64 to retain small extents next to large coordinates.
        let integer = self.0.iter().rev().fold(0.0, |head, &digit| {
            head * 4_294_967_296.0 + f64::from(digit)
        });
        integer * f64::from(f32::from_bits(1))
    }

    pub(super) fn sum(mut self, other: Self) -> Self {
        let mut carry = 0i64;
        for (digit, other) in self.0.iter_mut().zip(other.0) {
            carry += i64::from(*digit) + i64::from(other);
            *digit = carry as i32;
            carry = (carry - i64::from(*digit)) >> 32;
        }
        debug_assert_eq!(carry, 0);
        self
    }

    pub(super) fn exceeds(self, limit: f32) -> bool {
        Self::sign(&self.plus(-limit).0) > 0
    }

    pub(super) fn minus(mut self, other: Self) -> Self {
        let mut carry = 0i64;
        for (digit, other) in self.0.iter_mut().zip(other.0) {
            carry += i64::from(*digit) - i64::from(other);
            *digit = carry as i32;
            carry = (carry - i64::from(*digit)) >> 32;
        }
        debug_assert_eq!(carry, 0);
        self
    }
}

/// Keep preserved trailing whitespace in the placed advance while excluding
/// it from fit and min-content calculations.
#[derive(Clone, Copy, Default)]
pub(super) struct FittingAdvance {
    pub(super) full: Progress,
    pub(super) fitting: Progress,
}

impl FittingAdvance {
    pub(super) fn new(start: Progress) -> Self {
        Self {
            full: start,
            fitting: start,
        }
    }

    pub(super) fn with_inset(self, inset: f32) -> Self {
        Self {
            full: self.full.plus(inset),
            fitting: self.fitting.plus(inset),
        }
    }

    pub(super) fn text(self, width: f32, hangs: bool) -> Self {
        let full = self.full.plus(width);
        let fitting = if hangs { self.fitting } else { full };
        Self { full, fitting }
    }

    pub(super) fn edge(self, edge: InlineEdge) -> Self {
        if edge.margin == 0.0 && edge.border == 0.0 && edge.padding == 0.0 {
            return self;
        }
        let full = edge.widths().into_iter().fold(self.full, Progress::plus);
        // Border and padding interrupt hanging whitespace. A margin takes
        // space in both advances while the whitespace can still hang.
        let fitting = if edge.border != 0.0 || edge.padding != 0.0 {
            full
        } else {
            self.fitting.plus(edge.margin)
        };
        Self { full, fitting }
    }
}
