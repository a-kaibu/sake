//! IEEE 754 の単精度と倍精度の算術を、SSE と同じ規則でソフトウェアで正しく丸める。
//!
//! 丸めの方向と、FTZ (小さすぎる結果を 0 にする)・DAZ (非正規化数のオペランドを 0 として読む) は MXCSR から
//! 決める ([`Mode`])。小ささは丸めた後で判定する (x86 の規則。x87 の [`crate::f80`] と同じ)。NaN は SSE の規則:
//! 一つ目のオペランドが NaN ならそれを、そうでなければ二つ目を静かにして返し、無効な演算の結果は負の静かな
//! NaN (不定値)。ここは例外を隠したときの結果と、起きた例外と、結果が小さすぎたか (隠していない下位桁
//! あふれは、不正確でなくても小さすぎれば起きる) を返す。隠していない例外の扱いは実行器が決める。
//!
//! 照らし合わせる相手は、試験を動かしている実 CPU の SSE の命令 (checks/x86-oracle) と、Berkeley TestFloat 3e
//! (checks/testfloat、8086-SSE の規則)。

use sake_num::Clamped;

use crate::f80::{Exceptions, Rounding, jam, shift_round};

mod approx;

pub use self::approx::{reciprocal, reciprocal_root};

mod arithmetic;
pub use self::arithmetic::{add, mul, div, sqrt};
mod convert;
pub use self::convert::{compare, min_max, convert, from_int, integral, IntWidth, to_int};
mod unpacked;
use self::unpacked::{Operand, Unpacked, unpack, indefinite, infinity, finish, denormals, pair, with_denormals};

/// IEEE の形式。値は全て定数 (形から計算する引き算を実行時に持たない)。
pub(crate) struct Format {
    /// 仮数のビット数。
    pub(crate) fraction: u32,
    /// 符号のビットの位置 (仮数と指数のビット数の和)。
    pub(crate) sign: u32,
    /// 指数の欄の最大 (全て 1)。
    pub(crate) top: u64,
    /// 指数の偏り。
    pub(crate) bias: i32,
    /// 仮数の欄の全て 1。
    pub(crate) mantissa: u64,
    /// 静かな NaN のビット (仮数の最上位)。
    pub(crate) quiet: u64,
    /// 仮数を 80 ビットの仮数の整数ビットの下へ揃えるずらし (63 - 仮数のビット数)。
    pub(crate) widen: u32,
    /// 80 ビットの仮数から NaN の内容を取るずらし (64 - 仮数のビット数)。
    pub(crate) payload: u32,
    /// 整数ビットを 62 番目に置いた仮数で、丸めるビットの数 (62 - 仮数のビット数)。
    pub(crate) round: u32,
    /// 丸めるビットの半分 (1 << (round - 1))。
    pub(crate) half: u64,
    /// 丸めるビットの全て 1。
    pub(crate) below: u64,
    /// 整数ビットを 63 番目に置いた仮数で、精度より下のビットの全て 1 ((1 << widen) - 1)。
    pub(crate) beyond: u64,
    /// 最大の有限の値の指数と仮数の欄 ((top << fraction) - 1)。
    pub(crate) largest: u64,
}

/// 単精度。
pub(crate) const SINGLE: Format = Format {
    fraction: 23,
    sign: 31,
    top: 0xFF,
    bias: 127,
    mantissa: 0x7F_FFFF,
    quiet: 1 << 22,
    widen: 40,
    payload: 41,
    round: 39,
    half: 1 << 38,
    below: (1 << 39) - 1,
    beyond: (1 << 40) - 1,
    largest: 0x7F7F_FFFF,
};

/// 倍精度。
pub(crate) const DOUBLE: Format = Format {
    fraction: 52,
    sign: 63,
    top: 0x7FF,
    bias: 1023,
    mantissa: 0xF_FFFF_FFFF_FFFF,
    quiet: 1 << 51,
    widen: 11,
    payload: 12,
    round: 10,
    half: 1 << 9,
    below: (1 << 10) - 1,
    beyond: (1 << 11) - 1,
    largest: 0x7FEF_FFFF_FFFF_FFFF,
};

/// 形の定数が、仮数と指数 (`width` ビット) のビット数から決まる値と合う (コンパイルのときにだけ
/// 評価する。桁あふれは比べる値を変え、比べ方が失敗する)。
const fn consistent(format: &Format, width: u32) -> bool {
    format.sign == format.fraction.wrapping_add(width)
        && format.top == (1u64 << width).wrapping_sub(1)
        && format.bias > 0
        && format.bias.unsigned_abs() == (1u32 << width.wrapping_sub(1)).wrapping_sub(1)
        && format.mantissa == (1u64 << format.fraction).wrapping_sub(1)
        && format.quiet == 1u64 << format.fraction.wrapping_sub(1)
        && format.widen == 63u32.wrapping_sub(format.fraction)
        && format.payload == 64u32.wrapping_sub(format.fraction)
        && format.round == 62u32.wrapping_sub(format.fraction)
        && format.half == 1u64 << format.round.wrapping_sub(1)
        && format.below == (1u64 << format.round).wrapping_sub(1)
        && format.beyond == (1u64 << format.widen).wrapping_sub(1)
        && format.largest == (format.top << format.fraction).wrapping_sub(1)
}

const _: () = assert!(consistent(&SINGLE, 8) && consistent(&DOUBLE, 11));

/// 値の大きさ (単精度か倍精度か)。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Size {
    /// 単精度 (32 ビット。ビットは下位 32 ビットに置く)。
    Single,
    /// 倍精度 (64 ビット)。
    Double,
}

impl Size {
    /// もう一方の大きさ。
    #[must_use]
    #[flux_rs::spec(fn(Size[@s]) -> Size[if s == Size::Single { Size::Double } else { Size::Single }])]
    pub const fn other(self) -> Size {
        match self {
            Size::Single => Size::Double,
            Size::Double => Size::Single,
        }
    }

    /// 形式の定数。
    ///
    /// # 契約
    /// - 後: 単精度なら [`SINGLE`]、倍精度なら [`DOUBLE`] @test(ieee_arithmetic_matches_the_reference_cases)
    const fn format(self) -> &'static Format {
        match self {
            Size::Single => &SINGLE,
            Size::Double => &DOUBLE,
        }
    }
}

/// MXCSR が決める丸め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    /// 丸めの方向 (RC)。
    pub rounding: Rounding,
    /// 小さすぎる結果を同じ符号の 0 にする (FTZ が立ち、下位桁あふれを隠しているとき)。
    pub flush: bool,
    /// 非正規化数のオペランドを同じ符号の 0 として読む (DAZ)。
    pub daz: bool,
}

impl Mode {
    /// MXCSR の電源投入の値の丸め方 (最も近い値、FTZ・DAZ なし)。
    pub const NEAREST: Mode = Mode { rounding: Rounding::Nearest, flush: false, daz: false };
}

/// 演算の結果: 例外を隠したときの値のビット、起きた例外、結果が小さすぎたか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ieee {
    /// 値のビット (単精度は下位 32 ビット)。
    pub bits: u64,
    /// 起きた例外 (隠したときの規則: 下位桁あふれは小さすぎて不正確なときだけ)。
    pub raised: Exceptions,
    /// 丸めた後の結果が 0 でなく最小の正規化数より小さかった (隠していない下位桁あふれの条件)。
    pub tiny: bool,
    /// 指数の範囲を限らずに精度だけで丸めても値が変わる (隠していない上位桁あふれ・下位桁あふれのときの PE)。
    pub rounded: bool,
}

impl Ieee {
    /// # 契約
    /// - 後: ビット `bits`、例外 `raised`、小さすぎず、丸めで変わらない @test(sse_instructions_match_the_cpu)
    #[must_use]
    pub const fn exact(bits: u64, raised: Exceptions) -> Ieee {
        Ieee { bits, raised, tiny: false, rounded: false }
    }
}

/// 丸めた結果 (ビット、例外、切り上げたか、小さすぎたか)。
pub(crate) struct Packed {
    /// 値のビット。
    pub(crate) bits: u64,
    /// 起きた例外。
    pub(crate) raised: Exceptions,
    /// 絶対値を切り上げた。
    pub(crate) up: bool,
    /// 丸めた後の結果が最小の正規化数より小さい (0 でない)。
    pub(crate) tiny: bool,
}

/// 符号 `negative`、偏った指数 `field` (整数ビットの位置)、仮数 `significand` (ビット 63 が整数ビットで、下位の
/// ビットは外へ出たビットを寄せたもの) の有限の値を、形式 `format` へ方向 `rounding` で丸める (SoftFloat の
/// roundPackToF32・F64 と同じ規則、小ささは丸めた後で判定)。
///
/// # 契約
/// - 前: `significand` のビット 63 は 1 @caller
/// - 後: 正しく丸めたビット、起きた例外 (不正確・下位桁あふれ・上位桁あふれ)、絶対値を切り上げたか、丸めた後で小さすぎたか @test(ieee_arithmetic_matches_the_reference_cases)
pub(crate) fn round_to(format: &Format, negative: bool, field: i32, significand: u64, rounding: Rounding) -> Packed {
    let sign = u64::from(negative) << format.sign;
    let infinity = format.top << format.fraction;
    // 仮数を、整数ビットが 62 番目のビットに来るよう縮め (SoftFloat と同じ 2 ビットの余り)、外へ出た
    // ビットを寄せる。丸めるビットは下位の format.round ビット。
    let mut sig = jam(significand, 1);
    let nearest = rounding == Rounding::Nearest;
    let increment = if nearest { format.half } else if rounding.away(negative) { format.below } else { 0 };
    let mut raised = Exceptions::NONE;
    if field <= 0 {
        let tiny = field < 0 || sig.checked_add(increment).is_none_or(|sum| sum < (1u64 << 63));
        sig = jam(sig, u32::clamped(1i64 - crate::i32_to_i64(field)));
        let (rounded, inexact, up) = shift_round(sig, format.round, rounding, negative);
        if inexact {
            raised = raised.with(Exceptions::PRECISION);
            if tiny {
                raised = raised.with(Exceptions::UNDERFLOW);
            }
        }
        // 繰り上がって最小の正規化数になれば、指数の欄が 1 になる (足すだけで表せる)。
        return Packed { bits: sign | rounded, raised, up, tiny };
    }
    let last = i32::clamped(format.top).saturating_sub(1);
    if field >= last && (field > last || sig.checked_add(increment).is_none_or(|sum| sum >= (1u64 << 63))) {
        raised = raised.with(Exceptions::OVERFLOW).with(Exceptions::PRECISION);
        return if nearest || rounding.away(negative) {
            Packed { bits: sign | infinity, raised, up: true, tiny: false }
        } else {
            Packed { bits: sign | format.largest, raised, up: false, tiny: false }
        };
    }
    let (rounded, inexact, up) = shift_round(sig, format.round, rounding, negative);
    if inexact {
        raised = raised.with(Exceptions::PRECISION);
    }
    // rounded は整数ビットを含む (繰り上がれば次の指数): 指数の欄へ (field - 1) を足すと整数ビットが
    // 欄の 1 を足す。
    let packed = (u64::clamped(field - 1) << format.fraction).wrapping_add(rounded);
    Packed { bits: sign | packed, raised, up, tiny: false }
}
