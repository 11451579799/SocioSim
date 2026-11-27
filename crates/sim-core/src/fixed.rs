use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

/// Fixed-point scaling factor: 1.000000 unit == 1_000_000 micro-units.
/// Guarantees exact integer conservation (`== 0_i128`) with zero floating-point drift.
pub const MONEY_SCALE: i128 = 1_000_000;
pub const MONEY_DECIMALS: u32 = 6;

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Money(pub i128);

impl Money {
    pub const ZERO: Self = Self(0);

    pub fn checked_from_units(units: i128) -> Option<Self> {
        units.checked_mul(MONEY_SCALE).map(Self)
    }

    pub fn checked_mul_integer(self, factor: i128) -> Option<Self> {
        self.0.checked_mul(factor).map(Self)
    }

    pub fn checked_add(self, rhs: Self) -> Option<Self> {
        self.0.checked_add(rhs.0).map(Self)
    }

    pub fn checked_sub(self, rhs: Self) -> Option<Self> {
        self.0.checked_sub(rhs.0).map(Self)
    }

    pub(crate) fn checked_from_rounded_raw(raw: f64) -> Option<Self> {
        let upper = -(i128::MIN as f64);
        (raw >= i128::MIN as f64 && raw < upper).then_some(Self(raw as i128))
    }

    pub(crate) fn checked_from_f64(value: f64) -> Option<Self> {
        Self::checked_from_rounded_raw((value * MONEY_SCALE as f64).round())
    }

    pub(crate) fn checked_mul_rate(self, rate: f64) -> Option<Self> {
        if rate == 1.0 {
            return Some(self);
        }
        Self::checked_from_rounded_raw((self.0 as f64 * rate).round())
    }

    #[inline]
    pub fn from_f64(v: f64) -> Self {
        if !v.is_finite() {
            return Self::ZERO;
        }
        Self((v * MONEY_SCALE as f64).round() as i128)
    }

    #[inline]
    pub fn to_f64(self) -> f64 {
        self.0 as f64 / MONEY_SCALE as f64
    }

    #[inline]
    pub fn to_decimal(self) -> Decimal {
        Decimal::from_i128_with_scale(self.0, MONEY_DECIMALS)
    }

    #[inline]
    pub fn mul_rate(self, rate: f64) -> Self {
        if !rate.is_finite() {
            return Self::ZERO;
        }
        Self(((self.0 as f64) * rate).round() as i128)
    }

    #[inline]
    pub fn max_zero(self) -> Self {
        Self(self.0.max(0))
    }

    #[inline]
    pub fn min(self, other: Self) -> Self {
        Self(self.0.min(other.0))
    }

    #[inline]
    pub fn raw(self) -> i128 {
        self.0
    }
}

impl Add for Money {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self(self.0.saturating_add(rhs.0))
    }
}

impl AddAssign for Money {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        self.0 = self.0.saturating_add(rhs.0);
    }
}

impl Sub for Money {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self(self.0.saturating_sub(rhs.0))
    }
}

impl SubAssign for Money {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        self.0 = self.0.saturating_sub(rhs.0);
    }
}

impl Neg for Money {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self(-self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_money_helpers_keep_micro_units_exact_and_report_overflow() {
        assert_eq!(Money::checked_from_units(-3), Some(Money(-3_000_000)));
        assert_eq!(Money(11).checked_mul_integer(3), Some(Money(33)));
        assert_eq!(Money(2).checked_add(Money(1)), Some(Money(3)));
        assert_eq!(Money(2).checked_sub(Money(1)), Some(Money(1)));
        assert_eq!(Money::checked_from_units(i128::MAX), None);
        assert_eq!(Money(i128::MIN).checked_mul_integer(-1), None);
        assert_eq!(Money(i128::MAX).checked_add(Money(1)), None);
        assert_eq!(Money(i128::MIN).checked_sub(Money(1)), None);
    }
}
