//! 整数の語と浮動小数の要素の間の変換。

use sake_isa::Sign;
use sake_cpu::ieee::{self, IntWidth, Mode, Size};
use sake_cpu::inst::sse::Lane;
use sake_cpu::sse::lanes::{lane, signed};
use crate::ir::vector::ops::build;
use super::{Change, Layout, SIZES, exponent_of, is_nan, lane_of, layout, settled, sign_of};

/// 64 ビットの整数 `value` を大きさ `size` へ丸めた値。
///
/// # 契約
/// - 後: 最も近い値 (同じ近さなら偶数) へ丸めたビット @test(vector_nodes_mean_what_the_lane_functions_compute)
#[must_use]
pub fn from_word(sign: Sign, size: Size, value: u64) -> u64 {
    let near = |value: u64| ieee::from_int(size, value.cast_signed(), Mode::NEAREST).bits;
    if sign == Sign::Signed || value.cast_signed() >= 0 {
        return near(value);
    }
    // 最上位のビットが立つ符号なしの整数: 半分にして (落ちるビットは丸めが見分けるように残す) 変換し、2 倍する。
    let half = near(value >> 1 | value & 1);
    half.wrapping_add(1u64.wrapping_shl(layout(size).fraction))
}

/// 値 `x` を 0 の方へ丸めた、幅 `bits` (32 か 64) の整数。
///
/// # 契約
/// - 前: `bits` は 32 か 64 @caller
/// - 後: 範囲の外は近い方の端、NaN は 0 の整数 (上は 0) @test(vector_nodes_mean_what_the_lane_functions_compute)
#[must_use]
pub fn to_word(sign: Sign, size: Size, width: IntWidth, x: u64) -> u64 {
    if is_nan(size, x) {
        return 0;
    }
    let (bits, all) = match width {
        IntWidth::Dword => (32u32, u64::from(u32::MAX)),
        IntWidth::Qword => (64, u64::MAX),
    };
    let Layout { fraction, bias, .. } = layout(size);
    let negative = sign_of(size, x) != 0;
    let magnitude = x ^ sign_of(size, x);
    let exponent = exponent_of(size, magnitude);
    // 2 の `up` 乗以上、2 の `up + 1` 乗未満。
    let Some(up) = exponent.checked_sub(bias) else { return 0 };
    let top = 1u64.wrapping_shl(bits.wrapping_sub(1));
    let most = match sign {
        Sign::Signed => bits.wrapping_sub(1),
        Sign::Unsigned => bits,
    };
    if negative && sign == Sign::Unsigned {
        return 0;
    }
    if up >= most {
        return match (sign, negative) {
            (Sign::Signed, true) => top,
            (Sign::Signed, false) => top.wrapping_sub(1),
            (Sign::Unsigned, _) => all,
        };
    }
    let implicit = 1u64.wrapping_shl(fraction);
    let significand = magnitude & implicit.wrapping_sub(1) | implicit;
    let whole = if up >= fraction { significand.wrapping_shl(up.wrapping_sub(fraction)) } else { significand.wrapping_shr(fraction.wrapping_sub(up)) };
    (if negative { 0u64.wrapping_sub(whole) } else { whole }) & all
}

/// 32 ビットの欄の整数を 64 ビットへ広げた値。
pub(super) fn widened(sign: Sign, value: u64) -> u64 {
    match sign {
        Sign::Signed => signed(Lane::D, value).cast_unsigned(),
        Sign::Unsigned => value,
    }
}

impl Change {
    /// 全ての変換。
    pub(in crate::ir::vector) fn every() -> impl Iterator<Item = Change> {
        let ints = [Sign::Signed, Sign::Unsigned].into_iter().flat_map(|sign| SIZES.map(|size| [Change::FromInts(sign, size), Change::ToInts(sign, size)])).flatten();
        [Change::Promote, Change::Demote].into_iter().chain(ints)
    }

    /// 値。
    pub(in crate::ir::vector) fn apply(self, a: u128) -> u128 {
        let resized = |from: Size, bits: u64| settled(from.other(), ieee::convert(from, from.other(), bits, Mode::NEAREST).bits);
        // 四つの欄のうち、上の二つは 0。
        let low = |index: u32, value: u64| if index < 2 { value } else { 0 };
        match self {
            Change::Promote => build(Lane::Q, |index| resized(Size::Single, lane(a, Lane::D, index))),
            Change::Demote => build(Lane::D, |index| low(index, resized(Size::Double, lane(a, Lane::Q, index & 1)))),
            Change::FromInts(sign, size) => build(lane_of(size), |index| from_word(sign, size, widened(sign, lane(a, Lane::D, index)))),
            Change::ToInts(sign, Size::Single) => build(Lane::D, |index| to_word(sign, Size::Single, IntWidth::Dword, lane(a, Lane::D, index))),
            Change::ToInts(sign, Size::Double) => build(Lane::D, |index| low(index, to_word(sign, Size::Double, IntWidth::Dword, lane(a, Lane::Q, index & 1)))),
        }
    }
}
