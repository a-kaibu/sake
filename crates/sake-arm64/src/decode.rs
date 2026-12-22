//! 解読: 32 ビットの語から命令を作る。
//!
//! この CPU は Armv8.0-A の基本の命令に、CRC32 と LSE (一つの単位としての読み書き) を足したものである。
//! それより後に足された命令は、実機でその機能を持たない CPU と同じく未定義になる。
//! 結果が一つに決まらないと仕様が言う組 (書き戻すレジスタと読むレジスタが同じ LDR など) は、仕様が
//! 許す答えの一つの「未定義」に揃える。

use crate::bits::{field, field5, flag};
use crate::inst::{Cond, Inst, MemSize, Shift};
use crate::state::{Gpr, Index, Size};

mod branch;
mod immediate;
mod memory;
mod register;
mod system;

/// 解読を拒む理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// この CPU に無い命令。実機と同じく未定義の例外になる。
    Undefined,
    /// CPU にはある、浮動小数点と SIMD のレジスタを使う命令。[`Inst`] はこれを表さない。
    Vector,
}

/// 語 `word` の命令。
///
/// # 契約
/// - 拒む: この CPU に無い命令なら `Undefined`、浮動小数点と SIMD の命令なら `Vector` @test(sake-arm64::arm64 encodings::every_encoding_of_the_architecture_is_accepted_or_refused_as_listed)
/// - 後: 語が表す命令 @test(sake-arm64::arm64 oracle::every_recorded_case_matches_the_model_of_arm)
///
/// 篩型で絞らない: 語はビットの並びで、どの 32 ビットも受け取る
#[flux_rs::spec(fn(u32) -> Result<Inst, Refusal>)]
pub const fn decode(word: u32) -> Result<Inst, Refusal> {
    match field(word, 25, 4) {
        0b1000 | 0b1001 => immediate::decode(word),
        0b1010 | 0b1011 => branch::decode(word),
        0b0100 | 0b0110 | 0b1100 | 0b1110 => memory::decode(word),
        0b0101 | 0b1101 => register::decode(word),
        0b0111 | 0b1111 => Err(Refusal::Vector),
        _ => Err(Refusal::Undefined),
    }
}

/// ビット `low` からの 5 ビットが指すレジスタ (31 は 0)。
///
/// # 契約
/// - 後: 0 から 30 なら X、31 なら Zero
///
/// 篩型で絞らない: 語はビットの並びで、位置は 32 を法とする
#[flux_rs::spec(fn(u32, u32) -> Gpr)]
const fn reg(word: u32, low: u32) -> Gpr {
    match Index::new(field5(word, low)) {
        Some(index) => Gpr::X(index),
        None => Gpr::Zero,
    }
}

/// ビット `low` からの 5 ビットが指すレジスタ (31 は SP)。
///
/// # 契約
/// - 後: 0 から 30 なら X、31 なら Sp
///
/// 篩型で絞らない: 語はビットの並びで、位置は 32 を法とする
#[flux_rs::spec(fn(u32, u32) -> Gpr)]
const fn reg_or_sp(word: u32, low: u32) -> Gpr {
    match Index::new(field5(word, low)) {
        Some(index) => Gpr::X(index),
        None => Gpr::Sp,
    }
}

/// 語の一番上のビット (sf) が決める幅。
///
/// # 契約
/// - 後: ビット 31 が 1 なら X、0 なら W
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Size)]
const fn size(word: u32) -> Size {
    Size::from_sf(flag(word, 31))
}

/// シフトの種類の番号 (下位 2 ビット) が表す種類。
///
/// # 契約
/// - 後: 0 から順に LSL・LSR・ASR・ROR
///
/// 篩型で絞らない: 欄の値で、下位 2 ビットだけを読む
#[flux_rs::spec(fn(u32) -> Shift)]
const fn shift_kind(bits: u32) -> Shift {
    match bits % 4 {
        0 => Shift::Lsl,
        1 => Shift::Lsr,
        2 => Shift::Asr,
        _ => Shift::Ror,
    }
}

/// 要素の大きさの番号 (下位 2 ビット) が表す大きさ。
///
/// # 契約
/// - 後: 0 から順に 1・2・4・8 バイト
///
/// 篩型で絞らない: 欄の値で、下位 2 ビットだけを読む
#[flux_rs::spec(fn(u32) -> MemSize)]
const fn mem_size(bits: u32) -> MemSize {
    match bits % 4 {
        0 => MemSize::B1,
        1 => MemSize::B2,
        2 => MemSize::B4,
        _ => MemSize::B8,
    }
}

/// 条件の番号 (下位 4 ビット) が表す条件。
///
/// # 契約
/// - 後: 番号の条件 (14 と 15 は常に成り立つ)
///
/// 篩型で絞らない: 欄の値で、下位 4 ビットだけを読む
#[flux_rs::spec(fn(u32) -> Cond)]
const fn cond(bits: u32) -> Cond {
    match bits % 16 {
        0 => Cond::Eq,
        1 => Cond::Ne,
        2 => Cond::Hs,
        3 => Cond::Lo,
        4 => Cond::Mi,
        5 => Cond::Pl,
        6 => Cond::Vs,
        7 => Cond::Vc,
        8 => Cond::Hi,
        9 => Cond::Ls,
        10 => Cond::Ge,
        11 => Cond::Lt,
        12 => Cond::Gt,
        13 => Cond::Le,
        _ => Cond::Always,
    }
}
