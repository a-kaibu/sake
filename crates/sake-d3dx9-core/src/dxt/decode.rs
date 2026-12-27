//! 塊を色にほどく。

use super::*;

/// 展開の計算をする x87。呼び出し側の精度で式を計算し、変数に置くたびに単精度へ丸める。
#[derive(Clone, Copy)]
pub(super) struct Decoder(pub(super) Floats);

impl Decoder {
    pub(super) fn wide(self, value: f32) -> Wide {
        self.0.single(value.to_bits()).wide()
    }

    pub(super) fn stored(value: Wide) -> f32 {
        f32::from_bits(value.single().bits())
    }

    pub(super) fn times(self, value: f32, by: f32) -> f32 {
        Decoder::stored(self.wide(value) * self.wide(by))
    }

    /// `from` から `to` へ `part` の所の値。
    pub(super) fn between(self, from: f32, to: f32, part: f32) -> f32 {
        Decoder::stored(self.wide(from) + (self.wide(to) - self.wide(from)) * self.wide(part))
    }

    /// 塊 `bytes` の `at` 番目の画素。
    pub(super) fn texel(self, codec: Codec, bytes: &[u8], at: u32) -> Option<[f32; 4]> {
        let color = bytes.last_chunk::<8>()?;
        let [a0, a1, b0, b1, i0, i1, i2, i3] = *color;
        let (first, second) = (u16::from_le_bytes([a0, a1]), u16::from_le_bytes([b0, b1]));
        let index = u32::from_le_bytes([i0, i1, i2, i3]) >> (at.saturating_mul(2) % 32) & 3;
        let [red, green, blue] = self.mixed(first, second, index);
        let alpha = match codec {
            Codec::Dxt1 => {
                if first <= second && index == 3 {
                    0.0
                } else {
                    1.0
                }
            }
            Codec::Dxt2 | Codec::Dxt3 => {
                let word = u64::from_le_bytes(*bytes.first_chunk()?);
                let [low, ..] = (word >> (at.saturating_mul(4) % 64)).to_le_bytes();
                self.times(f32::from(low & 15), 1.0 / 15.0)
            }
            Codec::Dxt4 | Codec::Dxt5 => {
                let [end0, end1, n0, n1, n2, n3, n4, n5] = *bytes.first_chunk()?;
                let numbers = u64::from_le_bytes([n0, n1, n2, n3, n4, n5, 0, 0]);
                let [low, ..] = (numbers >> (at.saturating_mul(3) % 64)).to_le_bytes();
                self.interpolated(end0, end1, low & 7)
            }
        };
        let divided = |value: f32| {
            if !codec.premultiplied() {
                value
            } else if alpha == 0.0 {
                0.0
            } else {
                Decoder::stored(self.wide(value) * (self.wide(1.0) / self.wide(alpha))).min(1.0)
            }
        };
        Some([alpha, divided(red), divided(green), divided(blue)])
    }

    /// 端の色 `first`・`second` の塊の、番号 `index` の色。`first` が大きければ 4 色、そうでなければ 3 色と黒。
    pub(super) fn mixed(self, first: u16, second: u16, index: u32) -> [f32; 3] {
        let (from, to) = (self.unpacked(first), self.unpacked(second));
        let four = first > second;
        let part = match index {
            0 => return from,
            1 => return to,
            2 if four => 1.0 / 3.0,
            2 => 0.5,
            _ if four => 2.0 / 3.0,
            _ => return [0.0; 3],
        };
        let ([a, b, c], [d, e, f]) = (from, to);
        [self.between(a, d, part), self.between(b, e, part), self.between(c, f, part)]
    }

    /// 565 の色の赤・緑・青 (0 から 1)。
    pub(super) fn unpacked(self, word: u16) -> [f32; 3] {
        let unit = |shift: u32, top: u16| self.times(f32::from(word >> shift & top), 1.0 / f32::from(top));
        [unit(11, 31), unit(5, 63), unit(0, 31)]
    }

    /// DXT4・5 の端 `first`・`second` の、番号 `index` のアルファ。
    pub(super) fn interpolated(self, first: u8, second: u8, index: u8) -> f32 {
        let (from, to) = (self.times(f32::from(first), 1.0 / 255.0), self.times(f32::from(second), 1.0 / 255.0));
        let mix = |steps: u8| {
            let near = index.saturating_sub(1);
            let sum = self.wide(f32::from(steps.saturating_sub(near))) * self.wide(from) + self.wide(f32::from(near)) * self.wide(to);
            Decoder::stored(sum * self.wide(1.0 / f32::from(steps)))
        };
        match index {
            0 => from,
            1 => to,
            _ if first > second => mix(7),
            6 => 0.0,
            7 => 1.0,
            _ => mix(5),
        }
    }
}

/// 565 の色の赤・緑・青 (0 から 1)。
pub(super) fn unpacked(word: u16) -> [f32; 3] {
    let unit = |shift: u32, top: u16| f32::from(word >> shift & top) * (1.0 / f32::from(top));
    [unit(11, 31), unit(5, 63), unit(0, 31)]
}
