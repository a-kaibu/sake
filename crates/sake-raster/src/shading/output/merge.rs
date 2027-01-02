//! 画素を描く先へ書く: 混ぜか論理演算と、書く口。

use super::*;
use crate::texel::encode::{drawn, held};

/// 描く先への書き方。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Merge {
    /// 色とアルファの混ぜ方。混ぜなければ `None`。
    pub mixes: Option<[Mix; 2]>,
    /// 渡した係数。
    pub factor: Four<f32>,
    /// 書く要素。
    pub mask: Four<bool>,
    /// 整数の描く先の、前の値とのビットの演算。
    pub logic: Option<LogicOp>,
}

/// D3D11_LOGIC_OP の番号順の真理値表。ビット 3 は元も先も 1、ビット 2 は元だけ 1、ビット 1 は先だけ 1、ビット 0 はどちらも 0 の答え。
pub(super) const TRUTHS: [u8; 16] = [0b0000, 0b1111, 0b1100, 0b0011, 0b1010, 0b0101, 0b1000, 0b0111, 0b1110, 0b0001, 0b0110, 0b1001, 0b0100, 0b0010, 0b1101, 0b1011];

/// 演算する一要素の、元の値と先の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operands {
    /// 画素のシェーダが出した値。
    pub source: u8,
    /// 描く先の値。
    pub target: u8,
}

/// 元と先のビットごとの演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct LogicOp(u8);

impl LogicOp {
    /// D3D11_LOGIC_OP の番号 `number` の演算。
    ///
    /// # 契約
    /// - 拒む: 15 より大きい番号は `None`
    /// - 後: 番号の演算 @test(logic_ops_are_the_measured_ones)
    #[must_use]
    pub fn of(number: u32) -> Option<LogicOp> {
        TRUTHS.get(usize::try_from(number).ok()?).copied().map(LogicOp)
    }

    /// 真理値表の 4 ビット。
    #[must_use]
    pub(in crate::shading) const fn truth(self) -> u8 {
        self.0
    }

    /// 元の値と先の値の演算。
    ///
    /// # 契約
    /// - 後: ビットごとに真理値表の答え @test(logic_ops_are_the_measured_ones)
    #[must_use]
    pub const fn apply(self, Operands { source, target }: Operands) -> u8 {
        let [both, only_source, only_target, neither] = [source & target, source & !target, !source & target, !source & !target];
        let truth = self.0;
        let mut made = 0;
        if truth & 8 != 0 {
            made |= both;
        }
        if truth & 4 != 0 {
            made |= only_source;
        }
        if truth & 2 != 0 {
            made |= only_target;
        }
        if truth & 1 != 0 {
            made |= neither;
        }
        made
    }
}

/// 0 から 1 の値の、最も近い 8 ビットの値。
///
/// # 契約
/// - 後: NaN は 0、範囲の外は端、他は 255 倍に最も近い整数 (半分は偶数) @test(blend_words_are_the_measured_ones)
pub(in crate::shading) fn byte(value: f32) -> u8 {
    // 2^23 を足すと小数部が最も近い整数 (半分は偶数) へ丸まり、仮数の下の 8 ビットが答えになる。
    let [low, ..] = (unit(value) * 255.0 + 8_388_608.0).to_bits().to_le_bytes();
    low
}

impl Merge {
    /// 前の画素を読まずに、全ての要素を書くか。
    ///
    /// # 契約
    /// - 後: 混ぜず、書かない要素も無ければ真 @test(blend_words_are_the_measured_ones)
    #[must_use]
    pub(in crate::shading) const fn replaces(&self) -> bool {
        self.mixes.is_none() && self.logic.is_none() && matches!(self.mask, [true, true, true, true])
    }

    /// 元の色の語 `source` を、並び `pixels` の画素 `line` に混ぜる。
    ///
    /// # 契約
    /// - 後: 8 ビットの並びは [`Merge::bytes`]、単精度の並びは書く要素の語がそのまま、半精度の並びは [`drawn_half`] の語 @test(half_targets_keep_the_masked_parts) @test(blend_words_are_the_measured_ones) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(in crate::shading) fn pixel(&self, pixels: Pixels, source: Four<u32>, line: &mut [u8]) {
        if let Some([color, alpha]) = &self.mixes && let Some(format) = pixels.real() {
            self.floating(format, [color, alpha], source, line);
            return;
        }
        let bytes = match (pixels, line.first_chunk::<4>()) {
            (Pixels::Rgba, Some(under)) => self.bytes(source.map(f32::from_bits), *under),
            (Pixels::Bgra, Some(under)) => {
                let [blue, green, red, alpha] = *under;
                let [red, green, blue, alpha] = self.bytes(source.map(f32::from_bits), [red, green, blue, alpha]);
                [blue, green, red, alpha]
            }
            (Pixels::Singles | Pixels::Single, _) => {
                for ((old, new), wanted) in line.chunks_mut(4).zip(source).zip(self.mask) {
                    if wanted {
                        old.iter_mut().zip(new.to_le_bytes()).for_each(|(old, new)| *old = new);
                    }
                }
                return;
            }
            (Pixels::Coded(format), _) => {
                self.coded(format, source, line);
                return;
            }
            (Pixels::Halves, _) => {
                for ((old, new), wanted) in line.chunks_mut(2).zip(source).zip(self.mask) {
                    if wanted {
                        old.iter_mut().zip(drawn_half(new).to_le_bytes()).for_each(|(old, new)| *old = new);
                    }
                }
                return;
            }
            (Pixels::Whole(element), _) => {
                element.write(source, self.mask, line);
                return;
            }
            (Pixels::Uints, Some(under)) => {
                let mut made = *under;
                for ((old, new), wanted) in made.iter_mut().zip(source).zip(self.mask) {
                    if wanted {
                        *old = self.integer(new, *old);
                    }
                }
                made
            }
            (Pixels::Rgba | Pixels::Bgra | Pixels::Uints, None) => return,
        };
        line.iter_mut().zip(bytes).for_each(|(old, new)| *old = new);
    }

    /// 形 `format` の画素 `line` に、色の語 `source` を混ぜて書く。
    ///
    /// # 契約
    /// - 後: 混ぜるなら単精度の [`Merge::reals`] の値を書く @test(sake::guests d3d11writes::the_default_host_matches_windows)
    fn coded(&self, format: u32, source: Four<u32>, line: &mut [u8]) {
        let source = match &self.mixes {
            Some([color, alpha]) => {
                let real = source.map(f32::from_bits);
                Merge::reals([color, alpha], &real.map(unit), &held(format, line), &self.factor).map(f32::to_bits)
            }
            None => source,
        };
        drawn(format, source, self.mask, line);
    }

    /// 整数の描く先の一要素。実機は、論理の演算をしなければ 255 に収め、すれば下の 8 ビットで演算する。
    ///
    /// # 契約
    /// - 後: 演算が無ければ 255 との小さい方、あれば元の下の 8 ビットと先の演算 @test(logic_ops_are_the_measured_ones)
    pub(super) fn integer(&self, source: u32, target: u8) -> u8 {
        let [low, ..] = source.to_le_bytes();
        match self.logic {
            None => {
                let [fits, ..] = source.min(255).to_le_bytes();
                fits
            }
            Some(logic) => logic.apply(Operands { source: low, target }),
        }
    }

    /// 単精度で混ぜた色。
    ///
    /// # 契約
    /// - 後: 0 と 1 の間に収めて 8 ビットへ丸めた値 @test(uneven_mixes_keep_the_fraction) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn fine([color, alpha]: [&Mix; 2], source: &Four<f32>, target: &Four<f32>, given: &Four<f32>) -> Four<u8> {
        Merge::reals([color, alpha], source, target, given).map(byte)
    }

    /// 単精度で混ぜた、丸める前の色。
    ///
    /// # 契約
    /// - 後: 色とアルファの混ぜ方の値 @test(sake::guests d3d11writes::the_default_host_matches_windows)
    fn reals([color, alpha]: [&Mix; 2], source: &Four<f32>, target: &Four<f32>, given: &Four<f32>) -> Four<f32> {
        let mut made = [0.0; 4];
        for (part, ((made, new), old)) in made.iter_mut().zip(source).zip(target).enumerate() {
            let mix = if part == 3 { alpha } else { color };
            let (fresh, kept) = (new * mix.source.share(part, source, target, given), old * mix.target.share(part, source, target, given));
            *made = match mix.join {
                Join::Add => fresh + kept,
                Join::Subtract => fresh - kept,
                Join::Reverse => kept - fresh,
                Join::Min => new.min(*old),
                Join::Max => new.max(*old),
            };
        }
        made
    }

    /// 元の色 `source` を、赤・緑・青・アルファの順の画素 `under` に混ぜた画素。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の値。書かない要素は変わらない @test(blend_words_are_the_measured_ones) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(in crate::shading) fn bytes(&self, source: Four<f32>, under: Four<u8>) -> Four<u8> {
        let (exact, source) = (source, source.map(byte));
        let mut made = source;
        if let Some([color, alpha]) = &self.mixes && !color.even(*alpha) {
            made = Merge::fine([color, alpha], &exact.map(unit), &under.map(|part| f32::from(part) / 255.0), &self.factor);
        } else if let Some([color, alpha]) = &self.mixes {
            let given = self.factor.map(byte);
            for (part, (made, old)) in made.iter_mut().zip(under).enumerate() {
                let mix = if part == 3 { alpha } else { color };
                let new = mix.source.times(*made, part, source, under, given);
                let kept = mix.target.times(old, part, source, under, given);
                *made = match mix.join {
                    Join::Add => nearest(new.saturating_add(kept)),
                    Join::Subtract => nearest(new.saturating_sub(kept)),
                    Join::Reverse => nearest(kept.saturating_sub(new)),
                    Join::Min => old.min(*made),
                    Join::Max => old.max(*made),
                };
            }
        }
        for ((made, old), wanted) in made.iter_mut().zip(under).zip(self.mask) {
            if !wanted {
                *made = old;
            }
        }
        made
    }
}

/// 1 が 256 の値を四捨五入した 8 ビットの値。
///
/// # 契約
/// - 後: 256 分の 1 に最も近い整数。255 で止まる @test(blend_words_are_the_measured_ones)
pub(super) const fn nearest(value: u16) -> u8 {
    let [_, made] = value.saturating_add(128).to_le_bytes();
    made
}
