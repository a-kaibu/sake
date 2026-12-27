//! VARIANT の型の変換と演算の計算: 整数、DECIMAL、実数、日付、文字列。ゲストのメモリも状態も知らない。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod amount;
pub mod calendar;
pub mod date;
pub mod decimal;
pub mod digits;
pub mod figure;
pub mod locale;
pub mod math;
pub mod number;
pub mod parse;
pub mod show;

/// S_OK。
pub const S_OK: u32 = 0;
/// DISP_E_OVERFLOW。
pub const DISP_E_OVERFLOW: u32 = 0x8002_000A;
/// VT_DATE。
pub const DATE: u16 = 7;
/// VT_DECIMAL。
pub const DECIMAL: u16 = 0xE;

/// 64 ビットの値の、下の 32 ビットと上の 32 ビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Halves {
    /// 下の 32 ビット。
    pub low: u32,
    /// 上の 32 ビット。
    pub high: u32,
}

impl Halves {
    /// 一つの 64 ビットの値。
    #[must_use]
    pub fn joined(self) -> u64 {
        u64::from(self.high) << 32 | u64::from(self.low)
    }
}

#[cfg(test)]
mod tests;

/// 変えられない理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// 変えられない組か、読めない文字列 (DISP_E_TYPEMISMATCH)。
    Mismatch,
    /// 範囲の外 (DISP_E_OVERFLOW)。
    Overflow,
    /// 0 で割った (DISP_E_DIVBYZERO)。
    DivideByZero,
    /// 正しくない値 (E_INVALIDARG)。
    Invalid,
    /// 測っていない使い方。
    Unmeasured(Unmeasured),
}

/// 測っていない使い方。sake は oleaut32 の扱わない使い方にする。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unmeasured {
    /// NaN の日時の文字列
    DateNotNumber,
    /// 名前が離れずに続く、始めの午前か午後の印
    DateMarkBeforeName,
}
