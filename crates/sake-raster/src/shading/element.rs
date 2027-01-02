//! 型のあるバッファの要素を、レジスタの四つの語にする。
//!
//! 答えは CI の Windows の描画装置で測った (guest/d3d11bufread.golden): 持たない色は 0、持たないアルファは小数の口で 1.0、整数の口で 1。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::math;
use super::texture::wide::{Wide, half};

/// 読んだ値の型。シェーダーの宣言の答えの型と同じでなければならない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Class {
    /// 小数 (UNORM・SNORM・FLOAT)。
    Float,
    /// 符号の無い整数。
    Uint,
    /// 符号のある整数。
    Sint,
}

/// 要素の中の数の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Number {
    /// 0 から 1 の固定小数点。
    Unorm,
    /// -1 から 1 の固定小数点。
    Snorm,
    /// 浮動小数点 (16 か 32 ビット)。
    Float,
    /// 符号の無い整数。
    Uint,
    /// 符号のある整数。
    Sint,
}

/// 要素のバイトの並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Pack {
    /// 8 ビットの要素が `count` 個。
    Bytes(u8),
    /// 16 ビットの要素が `count` 個。
    Words(u8),
    /// 32 ビットの要素が `count` 個。
    Longs(u8),
    /// 8 ビットの青・緑・赤・アルファ。
    Bgra,
    /// 10・10・10・2 ビット。
    Ten,
    /// 指数を持つ 11・11・10 ビット。
    Eleven,
}

/// 型のあるバッファの要素の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Element {
    /// 並べ方。
    pub pack: Pack,
    /// 数の読み方。
    pub number: Number,
}

impl Element {
    /// R32_UINT の要素。
    pub const WORD: Element = Element { pack: Pack::Longs(1), number: Number::Uint };

    /// 一つの要素のバイト数。
    ///
    /// # 契約
    /// - 後: 1 から 16 @test(every_element_fills_what_it_lacks)
    #[must_use]
    pub fn size(self) -> u32 {
        match self.pack {
            Pack::Bytes(count) => u32::from(count),
            Pack::Words(count) => u32::from(count).saturating_mul(2),
            Pack::Longs(count) => u32::from(count).saturating_mul(4),
            Pack::Bgra | Pack::Ten | Pack::Eleven => 4,
        }
    }

    /// 読んだ値の型。
    ///
    /// # 契約
    /// - 後: 固定小数点と浮動小数点は小数 @test(every_element_fills_what_it_lacks)
    #[must_use]
    pub const fn class(self) -> Class {
        match self.number {
            Number::Unorm | Number::Snorm | Number::Float => Class::Float,
            Number::Uint => Class::Uint,
            Number::Sint => Class::Sint,
        }
    }

    /// 持つ要素 (赤・緑・青・アルファ)。
    ///
    /// # 契約
    /// - 後: 並べ方の要素の数の分 @test(every_element_fills_what_it_lacks)
    #[must_use]
    pub const fn present(self) -> [bool; 4] {
        match self.pack {
            Pack::Bytes(count) | Pack::Words(count) | Pack::Longs(count) => [count > 0, count > 1, count > 2, count > 3],
            Pack::Eleven => [true, true, true, false],
            Pack::Bgra | Pack::Ten => [true; 4],
        }
    }

    /// 要素の先頭から [`Element::size`] バイトを持つ `bytes` の、四つの語。
    ///
    /// # 契約
    /// - 後: 持たない色は 0、持たないアルファは 1 (足りないバイトは 0) @test(every_element_fills_what_it_lacks) @test(fixed_points_reach_their_ends)
    #[must_use]
    pub fn read(self, bytes: &[u8]) -> [u32; 4] {
        let mut raw = [0u8; 16];
        for (to, from) in raw.iter_mut().zip(bytes) {
            *to = *from;
        }
        let one = match self.class() {
            Class::Float => 1.0f32.to_bits(),
            Class::Uint | Class::Sint => 1,
        };
        let mut made = [0, 0, 0, one];
        match self.pack {
            Pack::Bytes(count) => {
                for ((to, byte), _) in made.iter_mut().zip(raw).zip(0..count) {
                    *to = self.value(u32::from(byte), 8);
                }
            }
            Pack::Words(count) => {
                for ((to, pair), _) in made.iter_mut().zip(raw.as_chunks::<2>().0).zip(0..count) {
                    *to = self.value(u32::from(u16::from_le_bytes(*pair)), 16);
                }
            }
            Pack::Longs(count) => {
                for ((to, four), _) in made.iter_mut().zip(raw.as_chunks::<4>().0).zip(0..count) {
                    *to = u32::from_le_bytes(*four);
                }
            }
            Pack::Bgra => {
                let [blue, green, red, alpha, ..] = raw;
                made = [red, green, blue, alpha].map(|byte| self.value(u32::from(byte), 8));
            }
            Pack::Ten => {
                let [a, b, c, d, ..] = raw;
                let word = u32::from_le_bytes([a, b, c, d]);
                made = [self.value(word & 0x3FF, 10), self.value(word >> 10 & 0x3FF, 10), self.value(word >> 20 & 0x3FF, 10), self.value(word >> 30, 2)];
            }
            Pack::Eleven => made = Wide::Eleven.read(raw).map(f32::to_bits),
        }
        made
    }

    /// 整数の要素の画素 `line` の、`mask` の要素に `source` の語を書く。
    ///
    /// # 契約
    /// - 後: 形に入らない値は近い方の端。持たない要素と `mask` の外は変えない。整数でない形は何も変えない @test(integers_are_clamped_to_their_ends) @test(sake::guests d3d11inttarget::the_default_host_matches_windows)
    pub fn write(self, source: [u32; 4], mask: [bool; 4], line: &mut [u8]) {
        match self.pack {
            Pack::Bytes(count) => self.store::<1>(source, mask, line, count),
            Pack::Words(count) => self.store::<2>(source, mask, line, count),
            Pack::Longs(count) => self.store::<4>(source, mask, line, count),
            Pack::Ten => {
                let Some(four) = line.first_chunk_mut::<4>() else { return };
                let mut word = u32::from_le_bytes(*four);
                for (((value, wanted), from), width) in source.into_iter().zip(mask).zip([0u32, 10, 20, 30]).zip([10u32, 10, 10, 2]) {
                    if wanted && self.number == Number::Uint {
                        let top = 1u32.unbounded_shl(width).wrapping_sub(1);
                        word = word & !top.unbounded_shl(from) | value.min(top).unbounded_shl(from);
                    }
                }
                *four = word.to_le_bytes();
            }
            Pack::Bgra | Pack::Eleven => {}
        }
    }

    /// `count` 個の、`SIZE` バイトの要素に書く。
    fn store<const SIZE: usize>(self, source: [u32; 4], mask: [bool; 4], line: &mut [u8], count: u8) {
        let width = sake_num::len32(SIZE).absent(Absent::PastEnd, 4).saturating_mul(8);
        // 符号の無い形の一番大きい値と、符号のある形の一番大きい値。
        let all = u32::MAX.unbounded_shr(32u32.saturating_sub(width));
        let half = all.unbounded_shr(1).cast_signed();
        for (((to, value), wanted), _) in line.as_chunks_mut::<SIZE>().0.iter_mut().zip(source).zip(mask).zip(0..count) {
            let kept = match self.number {
                Number::Uint => value.min(all),
                Number::Sint => value.cast_signed().clamp(!half, half).cast_unsigned(),
                Number::Unorm | Number::Snorm | Number::Float => return,
            };
            if wanted {
                to.iter_mut().zip(kept.to_le_bytes()).for_each(|(to, from)| *to = from);
            }
        }
    }

    /// 下の `width` ビット (16 まで) に値を持つ `bits` の語。
    fn value(self, bits: u32, width: u32) -> u32 {
        let top = 1u32.unbounded_shl(width).wrapping_sub(1);
        let signed = || {
            let unused = 32u32.saturating_sub(width);
            bits.unbounded_shl(unused).cast_signed().unbounded_shr(unused)
        };
        let real = |value: i32| math::from_int(value);
        match self.number {
            Number::Uint => bits,
            Number::Sint => signed().cast_unsigned(),
            Number::Unorm => (real(bits.cast_signed()) / real(top.cast_signed())).to_bits(),
            // 測った値は、割り算でなく逆数との積 (guest/d3d11bufread.golden)。
            Number::Snorm => (real(signed()) * real(top.unbounded_shr(1).cast_signed()).recip()).max(-1.0).to_bits(),
            Number::Float => half(math::short(i64::from(bits))).to_bits(),
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Class, Element, Number, Pack};

    fn elements() -> impl Strategy<Value = Element> {
        let packs = prop_oneof![(1u8..=4).prop_map(Pack::Bytes), (1u8..=4).prop_map(Pack::Words), (1u8..=4).prop_map(Pack::Longs), Just(Pack::Bgra), Just(Pack::Ten), Just(Pack::Eleven)];
        let numbers = prop_oneof![Just(Number::Unorm), Just(Number::Snorm), Just(Number::Float), Just(Number::Uint), Just(Number::Sint)];
        (packs, numbers).prop_map(|(pack, number)| Element { pack, number })
    }

    proptest! {
        #[test]
        fn every_element_fills_what_it_lacks(element in elements(), bytes in any::<[u8; 16]>()) {
            let size = element.size();
            let empty = element.read(&[]);
            let lacking = element.present().map(|has| !has);
            prop_assert!(lacking[3] == (empty[3] != 0) || matches!(element.pack, Pack::Eleven));
            prop_assert!((1..=16).contains(&size));
            let class = element.class();
            prop_assert_eq!(class == Class::Float, matches!(element.number, Number::Unorm | Number::Snorm | Number::Float));
            if let Pack::Bytes(1) | Pack::Words(1) | Pack::Longs(1) = element.pack {
                let [_, green, blue, alpha] = element.read(&bytes);
                let one = if class == Class::Float { 1.0f32.to_bits() } else { 1 };
                prop_assert_eq!([green, blue, alpha], [0, 0, one]);
            }
        }

        #[test]
        fn integers_are_clamped_to_their_ends(value in any::<u32>()) {
            let unsigned = Element { pack: Pack::Bytes(1), number: Number::Uint };
            let signed = Element { pack: Pack::Words(1), number: Number::Sint };
            let (mut byte, mut short) = ([7u8], [7u8; 2]);
            unsigned.write([value; 4], [true; 4], &mut byte);
            signed.write([value; 4], [true; 4], &mut short);
            prop_assert_eq!(u32::from(byte[0]), value.min(255));
            prop_assert_eq!(i32::from(i16::from_le_bytes(short)), value.cast_signed().clamp(-32_768, 32_767));
            unsigned.write([value; 4], [false; 4], &mut byte);
            prop_assert_eq!(u32::from(byte[0]), value.min(255));
        }

        #[test]
        fn fixed_points_reach_their_ends(count in 1u8..=4) {
            let unorm = Element { pack: Pack::Bytes(count), number: Number::Unorm };
            let snorm = Element { pack: Pack::Bytes(count), number: Number::Snorm };
            let [most, ..] = unorm.read(&[0xFF; 4]);
            let [least, ..] = snorm.read(&[0x80; 4]);
            prop_assert_eq!([f32::from_bits(most), f32::from_bits(least)], [1.0, -1.0]);
        }
    }
}
