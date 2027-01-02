//! 型のあるバッファの要素を、レジスタの四つの語にする。
//!
//! 答えは CI の Windows の描画装置で測った (guest/d3d11bufread.golden): 持たない色は 0、持たないアルファは小数の口で 1.0、整数の口で 1。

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
        fn fixed_points_reach_their_ends(count in 1u8..=4) {
            let unorm = Element { pack: Pack::Bytes(count), number: Number::Unorm };
            let snorm = Element { pack: Pack::Bytes(count), number: Number::Snorm };
            let [most, ..] = unorm.read(&[0xFF; 4]);
            let [least, ..] = snorm.read(&[0x80; 4]);
            prop_assert_eq!([f32::from_bits(most), f32::from_bits(least)], [1.0, -1.0]);
        }
    }
}
