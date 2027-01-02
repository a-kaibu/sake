//! 単精度の計算の丸めの向き。
//!
//! x86 の GDI+ は既定の丸め (最も近い値) で計算し、x64 の GDI+ は負の無限大の方向へ丸めて計算する (guest/x64gdipmath.golden)。
//! 丸めの向きは数の型で持つので、一つの式に二つの向きは混ざらない。

use std::ops::{Add, Div, Mul, Neg, Sub};

use sake_cpu::Operands;
use sake_cpu::f80::Rounding;
use sake_cpu::ieee::{self, Mode, Size};
use sake_save::Save;

use super::Real;
use super::ops::single;

/// 一つの丸めの向きで四則をする単精度の数。値そのものは [`Real`]。
pub trait Single: Copy + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Div<Output = Self> + Neg<Output = Self> {
    /// `value` の数。
    fn of(value: Real) -> Self;

    /// 値。
    fn real(self) -> Real;

    /// 符号つき整数から (CVTSI2SS)。
    fn whole(value: i32) -> Self;
}

impl Single for Real {
    fn of(value: Real) -> Real {
        value
    }

    fn real(self) -> Real {
        self
    }

    fn whole(value: i32) -> Real {
        Real::from_int(value)
    }
}

/// 負の無限大の方向へ丸める単精度の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Lowered(Real);

/// 負の無限大の方向へ丸める指定。
const DOWN: Mode = Mode { rounding: Rounding::Down, ..Mode::NEAREST };

/// 二つの数のビット。
fn operands(a: Lowered, b: Lowered) -> Operands<u64> {
    Operands { a: u64::from(a.0.bits()), b: u64::from(b.0.bits()) }
}

impl Single for Lowered {
    fn of(value: Real) -> Lowered {
        Lowered(value)
    }

    fn real(self) -> Real {
        self.0
    }

    /// # 契約
    /// - 後: `value` 以下の最大の単精度の数 @proptest(sake_vector::real::tests::lowered_arithmetic_is_the_largest_number_not_above_the_exact_answer)
    fn whole(value: i32) -> Lowered {
        Lowered(single(ieee::from_int(Size::Single, i64::from(value), DOWN).bits))
    }
}

impl Add for Lowered {
    type Output = Lowered;
    fn add(self, other: Lowered) -> Lowered {
        Lowered(single(ieee::add(Size::Single, operands(self, other), false, DOWN).bits))
    }
}

impl Sub for Lowered {
    type Output = Lowered;
    fn sub(self, other: Lowered) -> Lowered {
        Lowered(single(ieee::add(Size::Single, operands(self, other), true, DOWN).bits))
    }
}

impl Mul for Lowered {
    type Output = Lowered;
    fn mul(self, other: Lowered) -> Lowered {
        Lowered(single(ieee::mul(Size::Single, operands(self, other), DOWN).bits))
    }
}

impl Div for Lowered {
    type Output = Lowered;
    fn div(self, other: Lowered) -> Lowered {
        Lowered(single(ieee::div(Size::Single, operands(self, other), DOWN).bits))
    }
}

impl Neg for Lowered {
    type Output = Lowered;
    fn neg(self) -> Lowered {
        Lowered(self.0.minus())
    }
}
