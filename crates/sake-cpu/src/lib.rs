//! sake-cpu: x86-32 の命令の意味定義と参照実行器。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`inst`] | 命令の意味定義 (幅、レジスタ、フラグ、メモリ作用) |
//! | [`alu`] | 演算の値とフラグ。純粋な関数 |
//! | [`decode`] | バイト列から命令への解読 |
//! | [`exec`] | 明示的なメモリアクセスを通る参照実行器 |
//! | [`f80`] | x87 の 80 ビットの浮動小数点の演算 (丸め、精度、例外のフラグ) |
//! | [`fpu`] | x87 の状態 (レジスタのスタック、制御語、状態語) |
//! | [`segmented`] | セグメントのあるコード (実モード・16 ビットの保護モード) の状態と参照実行器 |
//!
//! OS の API、ホスト、kome のどれにも依存しない。対応範囲は i686 の整数命令と x87 の命令で、
//! 範囲の外の命令は [`exec::Exit::Unsupported`] として止まる (定義されていない命令の
//! 例外とは区別する)。
#![no_std]

extern crate alloc;

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。
#[cfg(flux)]
extern crate flux_core;

pub mod alu;
pub mod context;
pub mod decode;
pub mod exec;
pub mod f80;
pub mod fpu;
pub mod ieee;
pub mod inst;
pub mod segment;
#[cfg(kani)]
mod proofs;
pub mod segmented;
pub mod sse;
mod state;

pub use sake_isa::{Fraction, Operands, QuietNan};
pub use self::state::{Cpu, Flags, Masked, Part, Reg, RegBits, RegRef, Regs, Width};

// Flux は `From` の整数の広げ方を透過に見られず、機械整数の上限も篩型には入らない。
// この自明な変換だけを一箇所に信頼済みとして置き、添字・即値の範囲を失わないようにする。
/// `u8` を `usize` に広げる。
///
/// # 契約
/// - 後: `byte` と同じ値 (0 から 255) @test(widening_helpers_cover_the_whole_input_range)
#[flux_rs::trusted]
#[flux_rs::spec(fn(byte: u8) -> usize{v: v == byte && 0 <= v && v < 256})]
pub(crate) fn u8_to_usize(byte: u8) -> usize {
    usize::from(byte)
}

/// `u8` を `u32` に広げる。
///
/// # 契約
/// - 後: `byte` と同じ値 (0 から 255) @test(widening_helpers_cover_the_whole_input_range)
#[flux_rs::trusted]
#[flux_rs::spec(fn(byte: u8) -> u32{v: v == byte && 0 <= v && v < 256})]
pub(crate) fn u8_to_u32(byte: u8) -> u32 {
    u32::from(byte)
}

/// `u8` を `u16` に広げる。
///
/// # 契約
/// - 後: `byte` と同じ値 (0 から 255) @test(widening_helpers_cover_the_whole_input_range)
#[flux_rs::trusted]
#[flux_rs::spec(fn(byte: u8) -> u16{v: v == byte && 0 <= v && v < 256})]
pub(crate) fn u8_to_u16(byte: u8) -> u16 {
    u16::from(byte)
}

/// `u16` を `u32` に広げる。
///
/// # 契約
/// - 後: `word` と同じ値 (0 から 65535) @test(widening_helpers_cover_the_whole_input_range)
#[flux_rs::trusted]
#[flux_rs::spec(fn(word: u16) -> u32{v: v == word && 0 <= v && v < 65536})]
pub(crate) fn u16_to_u32(word: u16) -> u32 {
    u32::from(word)
}


/// `u16` を `i32` に広げる。
///
/// # 契約
/// - 後: `word` と同じ値 (0 から 65535) @test(widening_helpers_cover_the_whole_input_range)
#[flux_rs::trusted]
#[flux_rs::spec(fn(word: u16) -> i32{v: v == word && 0 <= v && v < 65536})]
pub(crate) fn u16_to_i32(word: u16) -> i32 {
    i32::from(word)
}

/// `u32` の下位 16 ビット。
///
/// # 契約
/// - 後: `value` の下位 2 バイト (65536 未満なら `value` と同じ値) @test(widening_helpers_cover_the_whole_input_range)
#[flux_rs::trusted]
#[flux_rs::spec(fn(value: u32) -> u16{v: value < 65536 => v == value})]
pub(crate) const fn u32_to_u16(value: u32) -> u16 {
    let [low, high, _, _] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// `u8` を `u64` に広げる。
///
/// # 契約
/// - 後: `byte` と同じ値 (0 から 255) @test(widening_helpers_cover_the_whole_input_range)
#[flux_rs::trusted]
#[flux_rs::spec(fn(byte: u8) -> u64{v: v == byte && 0 <= v && v < 256})]
pub(crate) fn u8_to_u64(byte: u8) -> u64 {
    u64::from(byte)
}

/// `i32` を `i64` に広げる。
///
/// # 契約
/// - 後: `value` と同じ値 @test(widening_helpers_cover_the_whole_input_range)
#[flux_rs::trusted]
#[flux_rs::spec(fn(value: i32) -> i64{v: v == value})]
pub(crate) fn i32_to_i64(value: i32) -> i64 {
    i64::from(value)
}

/// 128 以下の個数 (`leading_zeros`・`trailing_zeros` の戻り値) を `i32` にする。
///
/// # 契約
/// - 前: `count` は 128 以下 @flux
/// - 後: `count` と同じ値 (0 から 128) @test(widening_helpers_cover_the_whole_input_range)
#[flux_rs::trusted]
#[flux_rs::spec(fn(count: u32{count <= 128}) -> i32{v: v == count && 0 <= v && v <= 128})]
pub(crate) const fn count_to_i32(count: u32) -> i32 {
    count.cast_signed()
}

// usize が 32 ビット以上であることをコンパイル時に確かめる (u32_to_usize が値を変えずに広げる前提)。
const _: () = assert!(usize::BITS >= u32::BITS, "usize が 32 ビットより狭い");

/// `u32` を `usize` に広げる。
///
/// # 契約
/// - 後: `value` と同じ値 @test(widening_helpers_cover_the_whole_input_range)
#[flux_rs::trusted]
#[flux_rs::spec(fn(value: u32) -> usize{v: v == value})]
pub(crate) fn u32_to_usize(value: u32) -> usize {
    // usize は 32 ビット以上 (下の確かめ) なので、上下 16 ビットずつ広げて組めば値は変わらない。
    let [b0, b1, b2, b3] = value.to_le_bytes();
    (usize::from(u16::from_le_bytes([b2, b3])) << 16) + usize::from(u16::from_le_bytes([b0, b1]))
}

#[cfg(test)]
mod tests {
    /// 信頼済みの広げ方の仕様 (値はそのまま、入力の幅の範囲に収まる) を、全ての入力で確かめる。
    #[test]
    fn widening_helpers_cover_the_whole_input_range() {
        for word in 0..=u16::MAX {
            assert_eq!(super::u32_to_u16(u32::from(word)), word);
            assert_eq!(super::u32_to_u16(u32::from(word) | 0xA5A5_0000), word);
        }
        for byte in 0..=u8::MAX {
            assert_eq!(super::u8_to_usize(byte), usize::from(byte));
            assert!(super::u8_to_usize(byte) < 256);
            assert_eq!(super::u8_to_u32(byte), u32::from(byte));
            assert!(super::u8_to_u32(byte) < 256);
            assert_eq!(super::u8_to_u16(byte), u16::from(byte));
            assert!(super::u8_to_u16(byte) < 256);
        }
        for word in 0..=u16::MAX {
            assert_eq!(super::u16_to_u32(word), u32::from(word));
            assert!(super::u16_to_u32(word) < 65536);
            assert_eq!(super::u16_to_i32(word), i32::from(word));
        }
        for byte in 0..=u8::MAX {
            assert_eq!(super::u8_to_u64(byte), u64::from(byte));
        }
        for count in 0..=128u32 {
            assert_eq!(super::count_to_i32(count), i32::try_from(count).unwrap());
            assert!(super::count_to_i32(count) <= 128);
        }
        // 上下の 16 ビットのどちらの桁も確かめる (全ての上位と、下位の境目の値)。
        for high in 0..=u16::MAX {
            for low in [0u16, 1, 0x7FFF, 0x8000, 0xFFFE, u16::MAX] {
                let value = (u32::from(high) << 16) | u32::from(low);
                assert_eq!(super::u32_to_usize(value), usize::try_from(value).unwrap());
            }
        }
        assert_eq!(super::i32_to_i64(-1), -1i64);
        assert_eq!(super::i32_to_i64(i32::MAX), i64::from(i32::MAX));
        assert_eq!(super::i32_to_i64(i32::MIN), i64::from(i32::MIN));
    }
}
