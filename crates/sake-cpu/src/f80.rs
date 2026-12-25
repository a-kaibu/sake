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

use core::cmp::Ordering;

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

/// 起きた例外 (状態語のビット 0 から 5 と同じ並び)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Exceptions(u16);

impl Exceptions {
    /// 何も起きていない。
    pub const NONE: Exceptions = Exceptions(0);
    /// 無効な演算 (IE)。
    pub const INVALID: Exceptions = Exceptions(0x01);
    /// 非正規化数のオペランド (DE)。
    pub const DENORMAL: Exceptions = Exceptions(0x02);
    /// 0 による除算 (ZE)。
    pub const ZERO_DIVIDE: Exceptions = Exceptions(0x04);
    /// 上位桁あふれ (OE)。
    pub const OVERFLOW: Exceptions = Exceptions(0x08);
    /// 下位桁あふれ (UE)。
    pub const UNDERFLOW: Exceptions = Exceptions(0x10);
    /// 不正確な結果 (PE)。
    pub const PRECISION: Exceptions = Exceptions(0x20);

    /// 状態語の並びのビット。
    ///
    /// # 契約
    /// - 後: 状態語の並び (ビット 0 から 5) のビット @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    ///
    /// 篩型で絞らない: 例外はフラグのビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(Self) -> u16)]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// 状態語の並びのビットから (下位 6 ビットだけを見る)。
    ///
    /// # 契約
    /// - 後: `bits` の下位 6 ビットの例外。上のビットは捨てる @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    ///
    /// 篩型で絞らない: ビットは決まった位置だけを読むので全ての値を受け付け、戻り値は例外の入れ物
    #[flux_rs::spec(fn(u16) -> Exceptions)]
    pub const fn from_bits(bits: u16) -> Exceptions {
        Exceptions(bits & 0x3F)
    }

    /// DE を除いた例外。FST・FIST は非正規化数を知らせない (Intel SDM の例外の表に #D が無い。実機で確かめた)。
    ///
    /// # 契約
    /// - 後: DE だけを除いた並び @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn without_denormal(self) -> Exceptions {
        Exceptions(self.0 & !Exceptions::DENORMAL.0)
    }

    /// 値を浮動小数点の形でメモリへ書く変換 (FST m32・m64) が、制御語 `control` のもとで起こす例外。`denormal` は、結果が 0 でない
    /// 非正規化数か。下位桁あふれは、隠していなければ不正確でなくても起きる (Intel SDM 8.5.5)。
    ///
    /// # 契約
    /// - 前: 変換の例外と `denormal` は、同じ変換のもの @caller
    /// - 後: DE を除き、下位桁あふれを隠していなければ、非正規化数の結果に下位桁あふれを足した並び @test(x87_unmasked_exceptions_match_the_real_cpu) @test(sake-wasm::differential float::an_exact_tiny_store_is_refused_only_while_underflow_is_unmasked)
    ///
    /// 篩型で絞らない: 制御語はどの値でも (ビットを読むだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, bool, u16) -> Exceptions)]
    pub const fn storing(self, denormal: bool, control: u16) -> Exceptions {
        let raised = self.without_denormal();
        if denormal && control & Exceptions::UNDERFLOW.0 == 0 { raised.with(Exceptions::UNDERFLOW) } else { raised }
    }

    /// 両方の例外。
    ///
    /// # 契約
    /// - 後: `self` と `other` のどちらかにある例外の全て @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn with(self, other: Exceptions) -> Exceptions {
        Exceptions(self.0 | other.0)
    }

    /// `other` の例外を全て含むか。
    ///
    /// # 契約
    /// - 後: `other` の例外が全て `self` にあるとき `true` @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    pub const fn contains(self, other: Exceptions) -> bool {
        self.0 & other.0 == other.0
    }
}

/// 丸める精度 (制御語の PC)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    /// 24 ビット (PC = 0)。
    Single,
    /// 53 ビット (PC = 2)。
    Double,
    /// 64 ビット (PC = 3)。
    Extended,
}

impl Precision {
    /// 制御語の PC (ビット 8・9) から。予約の値 1 は、実機と同じく 64 ビットとして扱う
    /// (checks/x86-oracle が確かめる)。
    ///
    /// # 契約
    /// - 後: 制御語のビット 8・9 が 0 なら単精度、2 なら倍精度、3 と予約の 1 なら拡張精度 @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    ///
    /// 篩型で絞らない: 制御語は決まったビットだけを読むので全ての値を受け付け、戻り値は列挙型
    #[flux_rs::spec(fn(u16) -> Precision)]
    pub const fn from_control(control: u16) -> Precision {
        match (control >> 8) & 3 {
            0 => Precision::Single,
            2 => Precision::Double,
            _ => Precision::Extended,
        }
    }
}

/// 丸めの方向 (制御語の RC)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    /// 最も近い値 (同じ近さなら偶数)。
    Nearest,
    /// 負の無限大の方向。
    Down,
    /// 正の無限大の方向。
    Up,
    /// 0 の方向。
    Zero,
}

impl Rounding {
    /// 制御語の RC (ビット 10・11) から。
    ///
    /// # 契約
    /// - 後: 制御語のビット 10・11 が 0 なら最も近い値、1 なら負の方向、2 なら正の方向、3 なら 0 の方向 @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    ///
    /// 篩型で絞らない: 制御語は決まったビットだけを読むので全ての値を受け付け、戻り値は列挙型
    #[flux_rs::spec(fn(u16) -> Rounding)]
    pub const fn from_control(control: u16) -> Rounding {
        match (control >> 10) & 3 {
            0 => Rounding::Nearest,
            1 => Rounding::Down,
            2 => Rounding::Up,
            _ => Rounding::Zero,
        }
    }

    /// 符号 `negative` の値を、0 から遠ざかる方向へ丸めるか (方向つきの丸め)。
    ///
    /// # 契約
    /// - 後: 符号 `negative` の値の絶対値を大きくする方向の丸め (負の値の Down、正の値の Up) なら `true`
    pub(crate) const fn away(self, negative: bool) -> bool {
        match self {
            Rounding::Down => negative,
            Rounding::Up => !negative,
            Rounding::Nearest | Rounding::Zero => false,
        }
    }
}

/// FIST・FISTP が書く符号つき整数の幅。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Integer {
    /// 16 ビット (m16int)。
    I16,
    /// 32 ビット (m32int)。
    I32,
    /// 64 ビット (m64int)。
    I64,
}

impl Integer {
    /// (整数の不定値 = 最小の値、絶対値の上限 = 最小の値の絶対値)。
    ///
    /// # 契約
    /// - 後: (幅の最小の値 = 整数の不定値、その絶対値)
    ///
    /// 篩型で絞らない: 両端は幅の冪 (2^63 など) で、冪は篩型の整数には書けない
    #[flux_rs::spec(fn(Self) -> (i64, u64))]
    const fn range(self) -> (i64, u64) {
        match self {
            Integer::I16 => (-0x8000, 0x8000),
            Integer::I32 => (-0x8000_0000, 0x8000_0000),
            Integer::I64 => (i64::MIN, 1 << 63),
        }
    }
}

/// 80 ビットの値。メモリでは仮数 (8 バイト) の後に符号と指数 (2 バイト) が並ぶ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct F80 {
    /// 仮数 (ビット 63 が整数ビット)。
    pub significand: u64,
    /// 符号 (ビット 15) と指数 (ビット 0 から 14、偏り 0x3FFF)。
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
    /// # 契約
    /// - 後: 値 `value`、例外なし、切り上げていない
    const fn exact(value: F80) -> Rounded {
        Rounded { value, raised: Exceptions::NONE, up: false, wrapped: None }
    }

    /// # 契約
    /// - 後: 不定値 (負の静かな NaN) と無効な演算、切り上げていない
    const fn invalid() -> Rounded {
        Rounded { value: F80::INDEFINITE, raised: Exceptions::INVALID, up: false, wrapped: None }
    }

    /// # 契約
    /// - 後: 値・切り上げ・ずらした値は同じで、例外に `raised` を加えたもの
    const fn also(self, raised: Exceptions) -> Rounded {
        Rounded { value: self.value, raised: self.raised.with(raised), up: self.up, wrapped: self.wrapped }
    }

    /// 制御語 `control` のもとで起きる例外。
    ///
    /// # 契約
    /// - 後: 起きた例外。結果が小さすぎて `control` が下位桁あふれを隠していなければ、正確でも下位桁あふれを足す (隠していれば、正確な小さすぎる結果は例外を起こさない) @test(an_exact_tiny_result_is_refused_only_while_underflow_is_unmasked)
    ///
    /// 篩型で絞らない: 制御語はどの値でも (ビットを読むだけ)
    #[must_use]
    #[flux_rs::spec(fn(Rounded, u16) -> Exceptions)]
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
    ///
    /// 篩型で絞らない: バイト列からの再構成はビット演算で、値は篩型に載らない
    #[flux_rs::spec(fn([u8; 10]) -> F80)]
    pub const fn from_bytes(bytes: [u8; 10]) -> Self {
        let [a, b, c, d, e, f, g, h, i, j] = bytes;
        F80 { significand: u64::from_le_bytes([a, b, c, d, e, f, g, h]), sign_exponent: u16::from_le_bytes([i, j]) }
    }

    /// メモリの 10 バイト。
    ///
    /// # 契約
    /// - 後: 仮数 8 バイトの後に符号と指数 2 バイト (どちらも小さい順) @test(exception_bits_and_fields_read_back_what_was_written)
    #[must_use]
    ///
    /// 篩型で絞らない: バイト列への分解はビット演算で、値は篩型に載らない
    #[flux_rs::spec(fn(Self) -> [u8; 10])]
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
    ///
    /// # 契約
    /// - 後: 符号 `negative`、指数 `exponent` の下位 15 ビット、仮数 `significand` の値
    ///
    /// 篩型で絞らない: 指数は下位 15 ビットだけを読むので全ての値を受け付け、詰め込みはビット演算
    #[flux_rs::spec(fn(bool, u16, u64) -> F80)]
    const fn pack(negative: bool, exponent: u16, significand: u64) -> F80 {
        let sign: u16 = if negative { 0x8000 } else { 0 };
        F80 { significand, sign_exponent: sign | (exponent & 0x7FFF) }
    }

    /// 無限大。
    ///
    /// # 契約
    /// - 後: 符号 `negative` の無限大 (指数 0x7FFF、整数ビットだけの仮数)
    const fn infinity(negative: bool) -> F80 {
        F80::pack(negative, 0x7FFF, INTEGER)
    }

    /// 0。
    ///
    /// # 契約
    /// - 後: 符号 `negative` の 0
    const fn zero(negative: bool) -> F80 {
        F80::pack(negative, 0, 0)
    }

    /// 0 でない有限の値の (偏った指数、整数ビットの立った仮数)。非正規化数の指数は 1 より小さくなる。
    ///
    /// # 契約
    /// - 前: 値は 0 でない有限の値 @caller
    /// - 後: (偏った指数、整数ビットの立った仮数)。非正規化数は仮数を左へ寄せ、指数を寄せた分だけ 1 より小さくする
    #[flux_rs::spec(fn(Self) -> (i32{v: -63 <= v && v <= 32767}, u64))]
    fn unpack(self) -> (i32, u64) {
        if self.exponent() == 0 {
            let zeros = self.significand.leading_zeros();
            (1 - crate::count_to_i32(zeros), self.significand.checked_shl(zeros).unwrap_or(0))
        } else {
            (crate::u16_to_i32(self.exponent()), self.significand)
        }
    }

    /// 静かにした NaN。
    ///
    /// # 契約
    /// - 後: 仮数の静かな印 (ビット 62) を立てた値
    const fn quieted(self) -> F80 {
        F80 { significand: self.significand | QUIET, sign_exponent: self.sign_exponent }
    }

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

/// 上位 64 ビット。
///
/// # 契約
/// - 後: `value` の上位 64 ビット
///
/// 篩型で絞らない: 上位の取り出しはビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(u128) -> u64)]
const fn high(value: u128) -> u64 {
    low(value >> 64)
}

/// 下位 64 ビット。
///
/// # 契約
/// - 後: `value` の下位 64 ビット
///
/// 篩型で絞らない: 下位の取り出しはバイト列の再構成で、値は篩型に載らない
#[flux_rs::spec(fn(u128) -> u64)]
pub(crate) const fn low(value: u128) -> u64 {
    let [a, b, c, d, e, f, g, h, ..] = value.to_le_bytes();
    u64::from_le_bytes([a, b, c, d, e, f, g, h])
}

/// floor(sqrt(n)) を一桁ずつ求める。
/// 128 ビットの割り算 (商、余り)。除数は整数ビットの立った仮数で 0 にならない (0 なら (0, 0))。
/// Kani の証明では、どんな (商、余り) でも止まらないことを確かめるため、任意の値に置き換える
/// (u128 の割り算は Kani では解けない大きさになる)。
///
/// # 契約
/// - 後: (`dividend / divisor`、`dividend % divisor`)。`divisor` が 0 なら (0, 0)
///
/// 篩型で絞らない: 商と余りの関係は掛け算を含む (割り算の定義) ので篩型の整数には書けない
#[flux_rs::spec(fn(u128, u128) -> (u128, u128))]
fn wide_divide(dividend: u128, divisor: u128) -> (u128, u128) {
    (dividend.checked_div(divisor).unwrap_or(0), dividend.checked_rem(divisor).unwrap_or(0))
}

/// 平方根の整数部 (切り捨て)。足し引きは比べた後なので桁あふれしない (飽和で書き、止まる道を
/// 持たない)。Kani の証明では任意の値に置き換える。
///
/// # 契約
/// - 後: `n` の平方根の整数部 (根の平方は `n` 以下、根 + 1 の平方は `n` より大きい) @test(isqrt_is_the_floor_root)
///
/// 篩型で絞らない: 根は繰り返しで一桁ずつ求めるので篩型の検査器は追えない (性質は試験 isqrt_is_the_floor_root が確かめる)
#[flux_rs::spec(fn(u128) -> u128)]
const fn isqrt(n: u128) -> u128 {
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
///
/// # 契約
/// - 後: `a` か `b` が非正規化数なら DE、それ以外は例外なし
fn denormal_operands(a: F80, b: F80) -> Exceptions {
    if a.class() == Class::Denormal || b.class() == Class::Denormal { Exceptions::DENORMAL } else { Exceptions::NONE }
}

/// 二つのオペランドの NaN の規則。どちらも数なら `None`。受け付けない形は無効な演算。
///
/// # 契約
/// - 拒む: どちらも NaN でも受け付けない形でもなければ `None`
/// - 後: 受け付けない形があれば無効な演算と不定値。NaN があれば 8086 以降の規則で選んだ NaN を静かにした値と、SNaN があれば無効な演算
fn nan_operands(a: F80, b: F80) -> Option<Rounded> {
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

/// # 契約
/// - 後: `a + b` (`subtract` なら `a - b`) を精度と方向で正しく丸めた値、起きた例外、切り上げたか。厳密な 0 の和の符号は、負の方向の丸めのときだけ負
fn add_sub(a: F80, b: F80, subtract: bool, precision: Precision, rounding: Rounding) -> Rounded {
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
    let distance = u32::try_from(ex - ey).unwrap_or(u32::MAX);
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

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn of(value: f64) -> F80 {
        F80::from_f64_bits(value.to_bits()).value
    }

    #[test]
    fn a_third_at_each_precision() {
        let third = |precision| of(1.0).div(of(3.0), precision, Rounding::Nearest);
        let single = third(Precision::Single);
        assert_eq!((single.value.sign_exponent, single.value.significand), (0x3FFD, 0xAAAA_AB00_0000_0000));
        let double = third(Precision::Double);
        assert_eq!((double.value.sign_exponent, double.value.significand), (0x3FFD, 0xAAAA_AAAA_AAAA_A800));
        let extended = third(Precision::Extended);
        assert_eq!((extended.value.sign_exponent, extended.value.significand), (0x3FFD, 0xAAAA_AAAA_AAAA_AAAB));
        // 単精度と拡張精度は切り上げ、倍精度は切り捨て (外へ出る 11 ビットは 0x2AA で半分より小さい)。
        for (rounded, up) in [(single, true), (double, false), (extended, true)] {
            assert_eq!(rounded.raised, Exceptions::PRECISION);
            assert_eq!(rounded.up, up);
        }
    }

    #[test]
    fn invalid_operations_give_the_negative_indefinite() {
        let indefinite = F80 { significand: 0xC000_0000_0000_0000, sign_exponent: 0xFFFF };
        let infinity = F80 { significand: INTEGER, sign_exponent: 0x7FFF };
        assert_eq!(infinity.sub(infinity, Precision::Extended, Rounding::Nearest), Rounded { value: indefinite, raised: Exceptions::INVALID, up: false, wrapped: None });
        assert_eq!(F80::ZERO.div(F80::ZERO, Precision::Extended, Rounding::Nearest).value, indefinite);
        assert_eq!(of(-1.0).sqrt(Precision::Extended, Rounding::Nearest).value, indefinite);
        let by_zero = of(1.0).div(F80::ZERO, Precision::Extended, Rounding::Nearest);
        assert_eq!((by_zero.value, by_zero.raised), (infinity, Exceptions::ZERO_DIVIDE));
    }

    #[test]
    fn exception_bits_and_fields_read_back_what_was_written() {
        let all = [Exceptions::INVALID, Exceptions::DENORMAL, Exceptions::ZERO_DIVIDE, Exceptions::OVERFLOW, Exceptions::UNDERFLOW, Exceptions::PRECISION];
        let mut seen = Exceptions::NONE;
        for (at, one) in all.into_iter().enumerate() {
            assert_eq!(one.bits(), 1 << at);
            assert!(!seen.contains(one));
            seen = seen.with(one);
            assert!(seen.contains(one) && seen.contains(Exceptions::NONE));
        }
        assert_eq!(Exceptions::from_bits(0xFFFF), seen);
        assert_eq!(seen.bits(), 0x3F);
        assert_eq!([0, 1, 2, 3].map(|pc| Precision::from_control(pc << 8)), [Precision::Single, Precision::Extended, Precision::Double, Precision::Extended]);
        assert_eq!([0, 1, 2, 3].map(|rc| Rounding::from_control(rc << 10)), [Rounding::Nearest, Rounding::Down, Rounding::Up, Rounding::Zero]);
        let value = F80 { significand: 0x8123_4567_89AB_CDEF, sign_exponent: 0xC001 };
        let bytes = value.to_bytes();
        assert_eq!(bytes, [0xEF, 0xCD, 0xAB, 0x89, 0x67, 0x45, 0x23, 0x81, 0x01, 0xC0]);
        assert_eq!(F80::from_bytes(bytes), value);
        assert!(value.negative() && !value.abs().negative() && !value.neg().negative() && value.neg().neg() == value);
        assert_eq!((value.exponent(), value.abs().exponent(), value.neg().significand), (0x4001, 0x4001, value.significand));
        let classes = [
            (F80::ZERO, Class::Zero),
            (F80 { significand: 1, sign_exponent: 0 }, Class::Denormal),
            (F80::ONE, Class::Normal),
            (F80 { significand: INTEGER, sign_exponent: 0x7FFF }, Class::Infinity),
            (F80::INDEFINITE, Class::Quiet),
            (F80 { significand: INTEGER | 1, sign_exponent: 0x7FFF }, Class::Signaling),
            (F80 { significand: 1, sign_exponent: 0x3FFF }, Class::Unsupported),
        ];
        for (value, class) in classes {
            assert_eq!(value.class(), class);
            assert_eq!(value.is_nan(), matches!(class, Class::Quiet | Class::Signaling));
        }
    }

    /// 非正規化数は仮数を左へ寄せ、寄せた分だけ指数を 1 より小さくする (擬似非正規化数は寄せずに指数 1)。
    #[test]
    fn denormals_unpack_to_a_normalized_significand() {
        for bit in 0..64u32 {
            let value = F80 { significand: 1u64 << bit, sign_exponent: 0 };
            let shift = i32::try_from(63 - bit).unwrap();
            assert_eq!(value.unpack(), (1 - shift, 1u64 << 63), "ビット {bit}");
        }
        assert_eq!(F80 { significand: 0x0000_1234_5678_9ABC, sign_exponent: 0x8000 }.unpack(), (-18, 0x1234_5678_9ABC << 19));
        assert_eq!(F80 { significand: 1 << 63, sign_exponent: 0x4000 }.unpack(), (0x4000, 1 << 63));
    }

    proptest! {
        #[test]
        fn isqrt_is_the_floor_root(n in any::<u128>()) {
            let root = isqrt(n);
            prop_assert!(root.checked_mul(root).is_some_and(|square| square <= n));
            let next = root + 1;
            prop_assert!(next.checked_mul(next).is_none_or(|square| square > n));
        }

        /// 倍精度の精度で丸めた結果は、正規化数の範囲ではこの CPU の f64 の演算と同じ。
        #[test]
        fn double_precision_matches_the_host(a in any::<f64>(), b in any::<f64>()) {
            prop_assume!(a.is_normal() && b.is_normal());
            for (got, want) in [
                (of(a).add(of(b), Precision::Double, Rounding::Nearest), a + b),
                (of(a).sub(of(b), Precision::Double, Rounding::Nearest), a - b),
                (of(a).mul(of(b), Precision::Double, Rounding::Nearest), a * b),
                (of(a).div(of(b), Precision::Double, Rounding::Nearest), a / b),
                (of(a.abs()).sqrt(Precision::Double, Rounding::Nearest), a.abs().sqrt()),
            ] {
                if want.is_normal() {
                    prop_assert_eq!(got.value.to_f64_bits(Rounding::Nearest).0, want.to_bits());
                }
            }
        }

        #[test]
        fn f64_round_trips(bits in any::<u64>()) {
            let value = f64::from_bits(bits);
            prop_assume!(!value.is_nan());
            let (back, raised, _) = F80::from_f64_bits(bits).value.to_f64_bits(Rounding::Nearest);
            prop_assert_eq!(back, bits);
            prop_assert!(!raised.contains(Exceptions::PRECISION));
        }

        #[test]
        fn add_is_commutative(a in any::<u64>(), ea in any::<u16>(), b in any::<u64>(), eb in any::<u16>(), control in any::<u16>()) {
            let (x, y) = (F80 { significand: a, sign_exponent: ea }, F80 { significand: b, sign_exponent: eb });
            let (precision, rounding) = (Precision::from_control(control), Rounding::from_control(control));
            prop_assume!(!x.is_nan() && !y.is_nan());
            prop_assert_eq!(x.add(y, precision, rounding), y.add(x, precision, rounding));
            prop_assert_eq!(x.mul(y, precision, rounding), y.mul(x, precision, rounding));
        }
    }
}
