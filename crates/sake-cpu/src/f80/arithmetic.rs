//! 加減乗除と平方根。

use core::cmp::Ordering;
use sake_num::{Absent, Clamped, OrAbsent as _};
use super::round::round_pack;
use super::{BIAS, Class, Exceptions, F80, Precision, QUIET, Rounded, Rounding};

/// 上位 64 ビット。
pub(super) const fn high(value: u128) -> u64 {
    low(value >> 64)
}

/// 下位 64 ビット。
#[must_use]
pub const fn low(value: u128) -> u64 {
    let [a, b, c, d, e, f, g, h, ..] = value.to_le_bytes();
    u64::from_le_bytes([a, b, c, d, e, f, g, h])
}

/// floor(sqrt(n)) を一桁ずつ求める。
/// 128 ビットの割り算 (商、余り)。除数は整数ビットの立った仮数で 0 にならない (0 なら (0, 0))。
/// Kani の証明では、どんな (商、余り) でも止まらないことを確かめるため、任意の値に置き換える
/// (u128 の割り算は Kani では解けない大きさになる)。
pub(super) fn wide_divide(dividend: u128, divisor: u128) -> (u128, u128) {
    (dividend.checked_div(divisor).absent(Absent::DividedByZero, 0), dividend.checked_rem(divisor).absent(Absent::DividedByZero, 0))
}

/// 平方根の整数部 (切り捨て)。足し引きは比べた後なので桁あふれしない (飽和で書き、止まる道を
/// 持たない)。Kani の証明では任意の値に置き換える。
///
/// # 契約
/// - 後: `n` の平方根の整数部 (根の平方は `n` 以下、根 + 1 の平方は `n` より大きい) @test(isqrt_is_the_floor_root)
pub(super) const fn isqrt(n: u128) -> u128 {
    let mut rest = n;
    let mut root = 0u128;
    let mut bit = 1u128 << 126;
    while bit > rest {
        bit >>= 2;
    }
    while bit != 0 {
        let trial = root.saturating_add(bit);
        if rest >= trial {
            rest = rest.saturating_sub(trial);
            root = (root >> 1).saturating_add(bit);
        } else {
            root >>= 1;
        }
        bit >>= 2;
    }
    root
}

/// 非正規化数のオペランドがあれば DE。
pub(super) fn denormal_operands(a: F80, b: F80) -> Exceptions {
    if a.class() == Class::Denormal || b.class() == Class::Denormal { Exceptions::DENORMAL } else { Exceptions::NONE }
}

/// 二つのオペランドの NaN の規則。どちらも数なら `None`。受け付けない形は無効な演算。
pub(super) fn nan_operands(a: F80, b: F80) -> Option<Rounded> {
    let (ca, cb) = (a.class(), b.class());
    if ca == Class::Unsupported || cb == Class::Unsupported {
        return Some(Rounded::invalid());
    }
    let (na, nb) = (a.is_nan(), b.is_nan());
    if !na && !nb {
        return None;
    }
    let signaling = ca == Class::Signaling || cb == Class::Signaling;
    let raised = if signaling { Exceptions::INVALID } else { Exceptions::NONE };
    let chosen = match (na, nb) {
        (true, false) => a,
        (false, true) => b,
        // 一方だけが SNaN なら静かな方。どちらも同じ種類なら仮数の大きい方 (同じなら正の方)。
        _ if ca == Class::Signaling && cb == Class::Quiet => b,
        _ if ca == Class::Quiet && cb == Class::Signaling => a,
        _ => match (a.significand | QUIET).cmp(&(b.significand | QUIET)) {
            Ordering::Less => b,
            Ordering::Equal if a.negative() => b,
            Ordering::Greater | Ordering::Equal => a,
        },
    };
    Some(Rounded { value: chosen.quieted(), raised, up: false, wrapped: None })
}

/// `a + b` (`subtract` なら `a - b`) を精度と方向で正しく丸めた値、起きた例外、切り上げたか。厳密な 0 の和の符号は、負の方向の丸めのときだけ負。
pub(super) fn add_sub(a: F80, b: F80, subtract: bool, precision: Precision, rounding: Rounding) -> Rounded {
    if let Some(special) = nan_operands(a, b) {
        return special;
    }
    let denormal = denormal_operands(a, b);
    let b = if subtract { b.neg() } else { b };
    match (a.class(), b.class()) {
        (Class::Infinity, Class::Infinity) if a.negative() != b.negative() => return Rounded::invalid().also(denormal),
        (Class::Infinity, _) => return Rounded::exact(a).also(denormal),
        (_, Class::Infinity) => return Rounded::exact(b).also(denormal),
        (Class::Zero, Class::Zero) => {
            let negative = if a.negative() == b.negative() { a.negative() } else { rounding == Rounding::Down };
            return Rounded::exact(F80::zero(negative)).also(denormal);
        }
        (Class::Zero, _) => {
            let (exponent, significand) = b.unpack();
            return round_pack(b.negative(), exponent, significand, 0, precision, rounding).also(denormal);
        }
        (_, Class::Zero) => {
            let (exponent, significand) = a.unpack();
            return round_pack(a.negative(), exponent, significand, 0, precision, rounding).also(denormal);
        }
        _ => {}
    }
    let (ea, ma) = a.unpack();
    let (eb, mb) = b.unpack();
    // x は絶対値の大きい方。
    let ((sx, ex, mx), (sy, ey, my)) = if (ea, ma) >= (eb, mb) { ((a.negative(), ea, ma), (b.negative(), eb, mb)) } else { ((b.negative(), eb, mb), (a.negative(), ea, ma)) };
    let distance = u32::clamped(ex - ey);
    let x = u128::from(mx) << 63;
    let y_full = u128::from(my) << 63;
    let y = if distance >= 127 {
        1
    } else {
        let lost = y_full & !(u128::MAX << distance);
        (y_full >> distance) | u128::from(lost != 0)
    };
    // 大きい方を x に置いたので、引くときは x - y (差の絶対値と同じ)。
    let sum = if sx == sy { x.wrapping_add(y) } else { x.abs_diff(y) };
    if sum == 0 {
        return Rounded::exact(F80::zero(rounding == Rounding::Down)).also(denormal);
    }
    let zeros = sum.leading_zeros();
    let sum = sum << zeros;
    round_pack(sx, ex + 1 - crate::count_to_i32(zeros), high(sum), low(sum), precision, rounding).also(denormal)
}

impl F80 {
    /// 足し算 (`self + other`)。
    ///
    /// # 契約
    /// - 後: `self + other` を精度 `precision` と方向 `rounding` で正しく丸めた値、起きた例外、切り上げたか @test(double_precision_matches_the_host) @test(add_is_commutative) @kani(f80_add_never_panics) @test(arithmetic)
    #[must_use]
    pub fn add(self, other: F80, precision: Precision, rounding: Rounding) -> Rounded {
        add_sub(self, other, false, precision, rounding)
    }

    /// 引き算 (`self - other`)。
    ///
    /// # 契約
    /// - 後: `self - other` を精度 `precision` と方向 `rounding` で正しく丸めた値、起きた例外、切り上げたか。同じ符号の無限大の差は無効な演算 @test(double_precision_matches_the_host) @test(invalid_operations_give_the_negative_indefinite) @test(arithmetic)
    #[must_use]
    pub fn sub(self, other: F80, precision: Precision, rounding: Rounding) -> Rounded {
        add_sub(self, other, true, precision, rounding)
    }

    /// 掛け算。
    ///
    /// # 契約
    /// - 後: `self × other` を精度と方向で正しく丸めた値、起きた例外、切り上げたか。無限大と 0 の積は無効な演算 @test(double_precision_matches_the_host) @test(add_is_commutative) @kani(f80_mul_never_panics) @test(arithmetic)
    #[must_use]
    pub fn mul(self, other: F80, precision: Precision, rounding: Rounding) -> Rounded {
        if let Some(special) = nan_operands(self, other) {
            return special;
        }
        let denormal = denormal_operands(self, other);
        let negative = self.negative() != other.negative();
        let (a, b) = (self.class(), other.class());
        match (a, b) {
            (Class::Infinity, Class::Zero) | (Class::Zero, Class::Infinity) => return Rounded::invalid().also(denormal),
            (Class::Infinity, _) | (_, Class::Infinity) => return Rounded::exact(F80::infinity(negative)).also(denormal),
            (Class::Zero, _) | (_, Class::Zero) => return Rounded::exact(F80::zero(negative)).also(denormal),
            _ => {}
        }
        let (ea, ma) = self.unpack();
        let (eb, mb) = other.unpack();
        let mut product = u128::from(ma).wrapping_mul(u128::from(mb));
        let mut exponent = ea + eb - (BIAS - 1);
        if product >> 127 == 0 {
            product <<= 1;
            exponent -= 1;
        }
        round_pack(negative, exponent, high(product), low(product), precision, rounding).also(denormal)
    }

    /// 割り算 (`self / other`)。
    ///
    /// # 契約
    /// - 後: `self ÷ other` を精度と方向で正しく丸めた値、起きた例外、切り上げたか。有限の値を 0 で割ると符号つきの無限大と 0 による除算、0/0 と ∞/∞ は無効な演算 @test(a_third_at_each_precision) @test(invalid_operations_give_the_negative_indefinite) @test(double_precision_matches_the_host) @kani(f80_div_never_panics) @test(arithmetic)
    #[must_use]
    pub fn div(self, other: F80, precision: Precision, rounding: Rounding) -> Rounded {
        if let Some(special) = nan_operands(self, other) {
            return special;
        }
        let denormal = denormal_operands(self, other);
        let negative = self.negative() != other.negative();
        match (self.class(), other.class()) {
            (Class::Infinity, Class::Infinity) | (Class::Zero, Class::Zero) => return Rounded::invalid().also(denormal),
            (Class::Infinity, _) => return Rounded::exact(F80::infinity(negative)).also(denormal),
            (_, Class::Infinity) | (Class::Zero, _) => return Rounded::exact(F80::zero(negative)).also(denormal),
            // 0 で割るなら、非正規化数の被除数は DE を知らせない (実機で確かめた。checks/x86-oracle)。
            (_, Class::Zero) => return Rounded { value: F80::infinity(negative), raised: Exceptions::ZERO_DIVIDE, up: false, wrapped: None },
            _ => {}
        }
        let (ea, ma) = self.unpack();
        let (eb, mb) = other.unpack();
        let (dividend, exponent) = if ma >= mb { (u128::from(ma) << 63, ea - eb + BIAS) } else { (u128::from(ma) << 64, ea - eb + BIAS - 1) };
        let divisor = u128::from(mb);
        let (quotient, remainder) = wide_divide(dividend, divisor);
        let (more, rest) = wide_divide(remainder << 64, divisor);
        round_pack(negative, exponent, low(quotient), low(more) | u64::from(rest != 0), precision, rounding).also(denormal)
    }

    /// 平方根 (FSQRT)。
    ///
    /// # 契約
    /// - 後: 平方根を精度と方向で正しく丸めた値、起きた例外、切り上げたか。負の数 (-0 を除く) は無効な演算 @test(double_precision_matches_the_host) @test(invalid_operations_give_the_negative_indefinite) @kani(f80_sqrt_never_panics) @test(arithmetic)
    #[must_use]
    pub fn sqrt(self, precision: Precision, rounding: Rounding) -> Rounded {
        match self.class() {
            Class::Unsupported => return Rounded::invalid(),
            Class::Signaling => return Rounded { value: self.quieted(), raised: Exceptions::INVALID, up: false, wrapped: None },
            // 負の非正規化数も、無効な演算だけを知らせる (実機で確かめた。checks/x86-oracle)。
            Class::Infinity | Class::Normal | Class::Denormal if self.negative() => return Rounded::invalid(),
            Class::Quiet | Class::Zero | Class::Infinity => return Rounded::exact(self),
            Class::Normal | Class::Denormal => {}
        }
        let denormal = if self.class() == Class::Denormal { Exceptions::DENORMAL } else { Exceptions::NONE };
        let (exponent, significand) = self.unpack();
        let unbiased = exponent - BIAS;
        // 仮数を 2^63 か 2^64 倍した値の平方根が、整数ビットの立った 64 ビットの仮数になる。
        // 指数の半分は切り捨て (奇数なら (unbiased - 1) / 2 と同じ。div_euclid は負でも下へ丸める)。
        let result = unbiased.div_euclid(2).wrapping_add(BIAS);
        let radicand = if unbiased & 1 == 0 { u128::from(significand) << 63 } else { u128::from(significand) << 64 };
        let root = isqrt(radicand);
        // isqrt の根の平方は radicand を超えない (超えないことは試験 isqrt_is_the_floor_root が確かめる)。
        let remainder = radicand.wrapping_sub(root.wrapping_mul(root));
        // 端数が半分より大きいのは (root + 1/2)^2 < radicand のとき、すなわち remainder > root のとき。
        let extra = match (remainder == 0, remainder > root) {
            (true, _) => 0,
            (false, true) => 0xC000_0000_0000_0000,
            (false, false) => 0x4000_0000_0000_0000,
        };
        round_pack(false, result, low(root), extra, precision, rounding).also(denormal)
    }
}
