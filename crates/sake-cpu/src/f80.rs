//! x87 の 80 ビットの拡張精度の浮動小数点数 (符号 1 ビット、指数 15 ビット、明示の整数ビットを含む
//! 仮数 64 ビット) の算術を、ソフトウェアで正しく丸める。
//!
//! 丸めは IEEE 754 の規則で、x87 の決め方に合わせる: 結果は制御語の精度 (24・53・64 ビット) と方向で
//! 丸め、指数は 15 ビットのまま (精度を下げても指数の範囲は狭まらない)。小さすぎる結果は丸めた後で
//! 判定し (x86 の tininess after rounding)、例外を隠したときの下位桁あふれは不正確なときだけ起こす。
//! NaN は 8086 以降の規則 (SNaN は静かにし、二つなら仮数の大きい方、無効な演算の結果は負の
//! 「不定値」)。ここは例外を隠したときの結果と、起きた例外 ([`Exceptions`]) と、切り上げたか
//! (状態語の C1) を返す。隠していない例外の扱いは実行器が決める。
//!
//! 照らし合わせる相手は Berkeley SoftFloat 3 の roundPackToExtF80 (同じ規則の参照実装) と、実機の
//! x87 (checks/x86-oracle)。


mod bcd;
mod convert;
mod math;
mod round;
mod scale;
#[cfg(test)]
mod testing;
mod trig;
mod wide;

pub use self::math::Math;
pub use self::scale::{Extracted, Remainder};
pub use self::trig::{Function, Pi, Trig};

pub(crate) use self::round::{jam, shift_round};
use self::round::round_pack;

/// 80 ビットの値。メモリでは仮数 (8 バイト) の後に符号と指数 (2 バイト) が並ぶ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, sake_save::Save)]
pub struct F80 {
    /// 仮数 (ビット 63 が整数ビット)。
    #[save(1)]
    pub significand: u64,
    /// 符号 (ビット 15) と指数 (ビット 0 から 14、偏り 0x3FFF)。
    #[save(2)]
    pub sign_exponent: u16,
}

/// 指数の偏り。
const BIAS: i32 = 0x3FFF;
/// 整数ビット。
const INTEGER: u64 = 1 << 63;
/// 静かな NaN の印 (仮数のビット 62)。
const QUIET: u64 = 1 << 62;

/// 計算の結果: 例外を隠したときの値、起きた例外、切り上げたか (状態語の C1)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rounded {
    /// 値。
    pub value: F80,
    /// 起きた例外。
    pub raised: Exceptions,
    /// 丸めで絶対値が大きくなった。
    pub up: bool,
    /// 結果が小さすぎる (丸めた後で最小の正規化数より小さい、0 を除く) か大きすぎるとき、指数を 24576
    /// ずらして丸めた値。隠していない下位桁あふれ・上位桁あふれで、レジスタへはこの値を書く。
    pub wrapped: Option<Wrapped>,
}

/// 指数を 24576 ずらして丸めた値 (Intel SDM の、隠していない上位桁あふれ・下位桁あふれの結果)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wrapped {
    /// 値。
    pub value: F80,
    /// 丸めで外へ出たビットがあった。
    pub inexact: bool,
    /// 丸めで絶対値が大きくなった。
    pub up: bool,
}

impl Rounded {
    /// 値 `value`、例外なし、切り上げていない。
    const fn exact(value: F80) -> Rounded {
        Rounded { value, raised: Exceptions::NONE, up: false, wrapped: None }
    }

    /// 不定値 (負の静かな NaN) と無効な演算、切り上げていない。
    const fn invalid() -> Rounded {
        Rounded { value: F80::INDEFINITE, raised: Exceptions::INVALID, up: false, wrapped: None }
    }

    /// 値・切り上げ・ずらした値は同じで、例外に `raised` を加えたもの。
    const fn also(self, raised: Exceptions) -> Rounded {
        Rounded { value: self.value, raised: self.raised.with(raised), up: self.up, wrapped: self.wrapped }
    }

    /// 制御語 `control` のもとで起きる例外。
    ///
    /// # 契約
    /// - 後: 起きた例外。結果が小さすぎて `control` が下位桁あふれを隠していなければ、正確でも下位桁あふれを足す (隠していれば、正確な小さすぎる結果は例外を起こさない) @test(an_exact_tiny_result_is_refused_only_while_underflow_is_unmasked)
    #[must_use]
    pub const fn raised_under(self, control: u16) -> Exceptions {
        let tiny = self.wrapped.is_some() && !self.raised.contains(Exceptions::OVERFLOW);
        if tiny && control & Exceptions::UNDERFLOW.bits() == 0 { self.raised.with(Exceptions::UNDERFLOW) } else { self.raised }
    }
}

/// 値の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// 0。
    Zero,
    /// 非正規化数 (指数が 0 で仮数が 0 でない。整数ビットの立った擬似非正規化数を含む)。
    Denormal,
    /// 正規化数。
    Normal,
    /// 無限大。
    Infinity,
    /// 静かな NaN。
    Quiet,
    /// 信号を出す NaN。
    Signaling,
    /// 387 以降が受け付けない形 (整数ビットの無い非正規数、擬似 NaN、擬似無限大)。
    Unsupported,
}

impl F80 {
    /// 無効な演算の結果 (負の静かな NaN、「不定値」)。
    pub const INDEFINITE: F80 = F80 { significand: 0xC000_0000_0000_0000, sign_exponent: 0xFFFF };
    /// +0。
    pub const ZERO: F80 = F80 { significand: 0, sign_exponent: 0 };
    /// +1。
    pub const ONE: F80 = F80 { significand: INTEGER, sign_exponent: 0x3FFF };

    /// メモリの 10 バイトから。
    ///
    /// # 契約
    /// - 後: 先頭 8 バイトを仮数、後の 2 バイトを符号と指数 (どちらも小さい順) とする値。`to_bytes` の逆 @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 10]) -> Self {
        let [a, b, c, d, e, f, g, h, i, j] = bytes;
        F80 { significand: u64::from_le_bytes([a, b, c, d, e, f, g, h]), sign_exponent: u16::from_le_bytes([i, j]) }
    }

    /// メモリの 10 バイト。
    ///
    /// # 契約
    /// - 後: 仮数 8 バイトの後に符号と指数 2 バイト (どちらも小さい順) @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn to_bytes(self) -> [u8; 10] {
        let [a, b, c, d, e, f, g, h] = self.significand.to_le_bytes();
        let [i, j] = self.sign_exponent.to_le_bytes();
        [a, b, c, d, e, f, g, h, i, j]
    }

    /// 負か (符号ビット)。
    ///
    /// # 契約
    /// - 後: 符号ビット (ビット 15) が立っていれば `true` @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn negative(self) -> bool {
        self.sign_exponent & 0x8000 != 0
    }

    /// 指数の欄。
    ///
    /// # 契約
    /// - 後: 指数の欄 (符号を除く 15 ビット) @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16{v: v < 32768})]
    pub const fn exponent(self) -> u16 {
        // `& 0x7FFF` は `% 32768` と同じ (剰余なら篩型の検査器が範囲を追える)。
        self.sign_exponent % 32768
    }

    /// 値の種類。
    ///
    /// # 契約
    /// - 後: 指数 0 は 0 か非正規化数、指数 0x7FFF で整数ビットありは無限大・静かな NaN・信号を出す NaN、整数ビットの無いそれ以外は受け付けない形、残りは正規化数 @test(exception_bits_and_fields_read_back_what_was_written) @test(add_is_commutative)
    #[must_use]
    pub const fn class(self) -> Class {
        let integer = self.significand & INTEGER != 0;
        match (self.exponent(), integer) {
            (0, _) if self.significand == 0 => Class::Zero,
            (0, _) => Class::Denormal,
            (0x7FFF, true) if self.significand << 1 == 0 => Class::Infinity,
            (0x7FFF, true) if self.significand & QUIET != 0 => Class::Quiet,
            (0x7FFF, true) => Class::Signaling,
            (_, false) => Class::Unsupported,
            (_, true) => Class::Normal,
        }
    }

    /// NaN か。
    ///
    /// # 契約
    /// - 後: 静かな NaN か信号を出す NaN のとき `true` @test(f64_round_trips)
    #[must_use]
    pub const fn is_nan(self) -> bool {
        matches!(self.class(), Class::Quiet | Class::Signaling)
    }

    /// 符号を反転した値 (FCHS)。
    ///
    /// # 契約
    /// - 後: 仮数と指数は同じで、符号だけを反転した値 @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn neg(self) -> F80 {
        F80 { significand: self.significand, sign_exponent: self.sign_exponent ^ 0x8000 }
    }

    /// 絶対値 (FABS)。
    ///
    /// # 契約
    /// - 後: 仮数と指数は同じで、符号が正の値 @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn abs(self) -> F80 {
        F80 { significand: self.significand, sign_exponent: self.sign_exponent & 0x7FFF }
    }

    /// 符号・偏った指数・仮数から。
    const fn pack(negative: bool, exponent: u16, significand: u64) -> F80 {
        let sign: u16 = if negative { 0x8000 } else { 0 };
        F80 { significand, sign_exponent: sign | (exponent & 0x7FFF) }
    }

    /// 無限大。
    const fn infinity(negative: bool) -> F80 {
        F80::pack(negative, 0x7FFF, INTEGER)
    }

    /// 0。
    const fn zero(negative: bool) -> F80 {
        F80::pack(negative, 0, 0)
    }

    /// 0 でない有限の値の (偏った指数、整数ビットの立った仮数)。非正規化数の指数は 1 より小さくなる。
    #[flux_rs::spec(fn(Self) -> (i32{v: -63 <= v && v <= 32767}, u64))]
    fn unpack(self) -> (i32, u64) {
        if self.exponent() == 0 {
            let zeros = self.significand.leading_zeros();
            (1 - crate::count_to_i32(zeros), self.significand.unbounded_shl(zeros))
        } else {
            (crate::u16_to_i32(self.exponent()), self.significand)
        }
    }

    /// 静かにした NaN。
    const fn quieted(self) -> F80 {
        F80 { significand: self.significand | QUIET, sign_exponent: self.sign_exponent }
    }
}

#[cfg(test)]
mod tests;

mod control;
pub use self::control::{Exceptions, Precision, Rounding, Integer};
mod arithmetic;
use self::arithmetic::{denormal_operands, nan_operands};
pub use self::arithmetic::{low};
