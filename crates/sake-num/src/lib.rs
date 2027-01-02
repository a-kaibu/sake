//! 整数の幅の変換。
//!
//! 変換が失敗しうる所で、失敗を 0 などの別の値で読み替えて続けると、ゲストへ書く値や表の添字が黙って変わる。変換は、
//! 次のどれかの意味で書く。
//!
//! | 書き方 | 意味 |
//! | --- | --- |
//! | `From`・[`host_len`]・[`len64`] | 値は変わらない |
//! | [`Clamped::clamped`] | 範囲の外は、近い方の端で止める (経った時間・数え上げ・ずらす幅) |
//! | `T::try_from(..)?`・[`len32`] | 範囲の外は、呼ぶ側が拒む (ゲストへ返す値) |
//!
//! 値が無いときの代わりの値は、無い理由 [`Absent`] と一緒に書く ([`OrAbsent`])。
#![no_std]

mod absent;
mod endian;
mod float;
mod halves;
mod ratio;
mod table;

use core::num::NonZero;

pub use absent::{Absent, OrAbsent};
pub use endian::Endian;
pub use float::narrow;
pub use halves::Halves;
pub use ratio::{Ratio, mul_div};
pub use table::Table;

#[cfg(flux)]
extern crate flux_core;

const _: () = assert!(usize::BITS >= u32::BITS && usize::BITS <= u64::BITS, "ホストの usize は 32 ビットか 64 ビット");

/// 32 ビットの長さ・添字をホストの `usize` にする。ホストの `usize` は 32 ビット以上なので値は変わらない
/// (上のコンパイル時の確かめ)。
#[must_use]
#[inline]
pub fn host_len(len: u32) -> usize {
    usize::clamped(len)
}

/// `usize` の長さを 64 ビットにする。`usize` は 64 ビット以下なので値は変わらない (上のコンパイル時の確かめ)。
#[must_use]
#[inline]
pub fn len64(len: usize) -> u64 {
    u64::clamped(len)
}

/// `usize` の長さを 32 ビットにする。収まらなければ `None`。
#[must_use]
#[inline]
pub fn len32(len: usize) -> Option<u32> {
    u32::try_from(len).ok()
}

/// `From` の値を、この型の範囲に収める。
pub trait Clamped<From>: Sized {
    /// 範囲の中の値はそのまま、外の値は近い方の端にする。
    #[must_use]
    fn clamped(value: From) -> Self;
}

/// 変換元が負にならない組と、負になる組の [`Clamped`]。
macro_rules! clamped {
    ($(unsigned $from:ty => $($to:ty),+;)* $(signed $negative:ty => $($into:ty),+;)*) => {
        $($(impl Clamped<$from> for $to {
            #[inline]
            fn clamped(value: $from) -> $to {
                match <$to>::try_from(value) {
                    Ok(value) => value,
                    Err(_) => <$to>::MAX,
                }
            }
        })+)*
        $($(impl Clamped<$negative> for $into {
            #[inline]
            fn clamped(value: $negative) -> $into {
                match <$into>::try_from(value) {
                    Ok(value) => value,
                    Err(_) if value < 0 => <$into>::MIN,
                    Err(_) => <$into>::MAX,
                }
            }
        })+)*
    };
}

clamped! {
    unsigned u16 => u8;
    unsigned u32 => u8, u16, usize, i16, i32;
    unsigned u64 => u8, u16, u32, usize, i16, i32, i64;
    unsigned u128 => u8, u16, u32, u64, i64;
    unsigned usize => u8, u16, u32, u64, i32, i64;
    signed i16 => u8, u16, u32, u64, usize;
    signed i32 => u8, u16, u32, u64, usize, i16;
    signed i64 => u8, u16, u32, u64, usize, i16, i32;
    signed i128 => u8, u16, u32, u64, usize, i32, i64;
}

/// 語の下の 16 ビット (WORD の引数。上の語は呼ぶ側の残り)。
///
/// # 契約
/// - 後: 下の 16 ビット @test(sake::guests charlower::the_default_host_matches_windows)
#[must_use]
pub const fn low_half(value: u32) -> u16 {
    let [low, high, ..] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// `bytes` の `at` からの `N` バイト (外は 0)。構造体の欄を読む。
///
/// # 契約
/// - 後: 中の欄はそのまま、外は 0 @test(sake-num tests::a_field_is_read_where_it_lies)
#[must_use]
pub fn field<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    let mut out = [0; N];
    for (byte, from) in out.iter_mut().zip(bytes.iter().skip(at)) {
        *byte = *from;
    }
    out
}

/// 64 ビットの値の下の 32 ビット。
///
/// # 契約
/// - 後: 下の 32 ビット @test(sake-num tests::the_low_word_drops_the_upper_bits)
#[must_use]
pub const fn low_word(value: u64) -> u32 {
    let [a, b, c, d, ..] = value.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

/// 256 個の表 `table` の、`at` 番目。どのバイトも表の中を指す。
///
/// # 契約
/// - 後: 表の `at` 番目 @test(sake-num tests::every_byte_has_its_entry)
#[must_use]
#[inline]
pub fn by_byte<T>(table: &[T; 256], at: u8) -> &T {
    let [first, ..] = table;
    table.get(usize::from(at)).unwrap_or(first)
}

/// 0 なら 1 にした数。割る数に使う。
pub trait AtLeastOne {
    /// 0 にならない型。
    type NonZero;

    /// 0 なら 1、他はその数。
    #[must_use]
    fn at_least_one(self) -> Self::NonZero;
}

/// 符号の無い整数の [`AtLeastOne`]。
macro_rules! at_least_one {
    ($($int:ty),+) => {
        $(impl AtLeastOne for $int {
            type NonZero = NonZero<$int>;

            #[inline]
            fn at_least_one(self) -> NonZero<$int> {
                NonZero::<$int>::new(self).unwrap_or(NonZero::<$int>::MIN)
            }
        })+
    };
}

at_least_one!(u8, u16, u32, u64, u128, usize);

/// 文字の形のとおりに書いた GUID (`0x00000000_0000_0000_C000_000000000046`) の、メモリの 16 バイト。
///
/// # 契約
/// - 後: Data1・Data2・Data3 は小さい桁から、残りは書いた順 @test(a_guid_reads_back_as_its_text)
#[must_use]
pub const fn guid(text: u128) -> [u8; 16] {
    let [a3, a2, a1, a0, b1, b0, c1, c0, d0, d1, d2, d3, d4, d5, d6, d7] = text.to_be_bytes();
    [a0, a1, a2, a3, b0, b1, c0, c1, d0, d1, d2, d3, d4, d5, d6, d7]
}

/// Data1 だけを `data1` に替えた GUID。Data1 だけが違う GUID の組を書くのに使う。
///
/// # 契約
/// - 後: 他の 12 バイトは `guid` のまま @test(a_guid_reads_back_as_its_text)
#[must_use]
pub const fn with_data1(guid: [u8; 16], data1: u32) -> [u8; 16] {
    let [_, _, _, _, b0, b1, c0, c1, d0, d1, d2, d3, d4, d5, d6, d7] = guid;
    let [a0, a1, a2, a3] = data1.to_le_bytes();
    [a0, a1, a2, a3, b0, b1, c0, c1, d0, d1, d2, d3, d4, d5, d6, d7]
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::format;

    use super::{AtLeastOne as _, Clamped, by_byte, guid, host_len, len32, len64, with_data1};
    use proptest::prelude::{any, prop_assert_eq, proptest};

    #[test]
    fn values_outside_the_range_stop_at_the_near_end() {
        assert_eq!([u8::clamped(-1_i32), u8::clamped(255_i32), u8::clamped(256_i32)], [0, 255, 255]);
        assert_eq!([i32::clamped(i64::MIN), i32::clamped(-5_i64), i32::clamped(i64::MAX)], [i32::MIN, -5, i32::MAX]);
        assert_eq!([u32::clamped(-1_i64), u32::clamped(u64::MAX), u32::clamped(7_u64)], [0, u32::MAX, 7]);
    }

    #[test]
    fn only_zero_becomes_one() {
        assert_eq!([0_u32, 1, 7].map(|value| value.at_least_one().get()), [1, 1, 7]);
    }

    #[test]
    fn every_byte_has_its_entry() {
        let table: [u16; 256] = core::array::from_fn(|at| u16::clamped(at) * 3);
        assert!((0..=u8::MAX).all(|at| *by_byte(&table, at) == u16::from(at) * 3));
    }

    proptest! {
        #[test]
        fn a_field_is_read_where_it_lies(bytes in proptest::collection::vec(any::<u8>(), 0..8), at in 0usize..10) {
            let want: [u8; 4] = core::array::from_fn(|i| bytes.get(at.wrapping_add(i)).copied().unwrap_or(0));
            prop_assert_eq!(super::field::<4>(&bytes, at), want);
        }

        #[test]
        fn the_low_word_drops_the_upper_bits(low in any::<u32>(), high in any::<u32>()) {
            prop_assert_eq!(super::low_word(u64::from(high) << 32 | u64::from(low)), low);
        }

        #[test]
        fn a_guid_reads_back_as_its_text(text in any::<u128>(), data1 in any::<u32>()) {
            let shown = |bytes: [u8; 16]| {
                let [a0, a1, a2, a3, b0, b1, c0, c1, rest @ ..] = bytes;
                let (first, second, third) = (u32::from_le_bytes([a0, a1, a2, a3]), u16::from_le_bytes([b0, b1]), u16::from_le_bytes([c0, c1]));
                format!("{first:08x}{second:04x}{third:04x}{:016x}", u64::from_be_bytes(rest))
            };
            let written = format!("{text:032x}");
            let replaced = format!("{data1:08x}{}", &written[8..]);
            prop_assert_eq!(shown(guid(text)), written);
            prop_assert_eq!(shown(with_data1(guid(text), data1)), replaced);
        }

        #[test]
        fn lengths_convert_without_loss(len in any::<u32>(), big in any::<usize>()) {
            prop_assert_eq!(u32::try_from(host_len(len)), Ok(len));
            prop_assert_eq!(len32(host_len(len)), Some(len));
            prop_assert_eq!(usize::try_from(len64(big)), Ok(big));
            prop_assert_eq!(len32(big).map(host_len), Some(big).filter(|&big| u32::try_from(big).is_ok()));
        }

        #[test]
        fn clamping_is_the_same_as_a_wider_clamp(value in any::<i64>()) {
            let wide = |low: i64, high: i64| value.clamp(low, high);
            prop_assert_eq!(i64::from(u8::clamped(value)), wide(0, 0xFF));
            prop_assert_eq!(i64::from(u16::clamped(value)), wide(0, 0xFFFF));
            prop_assert_eq!(i64::from(i16::clamped(value)), wide(-0x8000, 0x7FFF));
            prop_assert_eq!(i64::from(u32::clamped(value)), wide(0, 0xFFFF_FFFF));
            prop_assert_eq!(i64::from(i32::clamped(value)), wide(-0x8000_0000, 0x7FFF_FFFF));
        }
    }
}
