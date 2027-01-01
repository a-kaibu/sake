//! 画素シェーダーの答えを、深さとステンシルの試しの後で、描く先に混ぜる。
//!
//! CI の Windows の描画装置 (Microsoft Basic Render Driver) の規則 (guest/d3d11draw.golden):
//! - 四つの 8 ビットの描く先は、色を先に 8 ビットへ (最も近い値、半分は偶数へ) 丸め、値を 256 倍、係数を 257 倍した 16 ビットどうしの
//!   積の上の 16 ビットを足して、256 分の 1 へ四捨五入する。係数が 1 の値はそのまま 256 倍。
//!   色とアルファの係数か演算が (アルファの要素で見て) 違うときと、飽和の係数を使うときは、丸めずに 0 と 1 の間に収めた色を単精度で混ぜ、
//!   最後に 8 ビットへ丸める。
//! - 深さは描く範囲の手前と奥の間に収め、単精度のまま比べて書く。

mod merge;

mod floating;

pub use self::merge::{Merge, Operands, LogicOp};
pub(super) use self::merge::byte;

mod mix;

pub use self::mix::{Weight, Join, Mix};

mod stencil;

mod coverage;

pub(super) use self::coverage::covered;

pub use self::stencil::{Compare, Keep, Side, Stencil, Test, Depths};

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::math::unit;
use crate::texel::encode::{Tie, drawn_half, unorm};
use super::paint::Pixels;

/// 四つの値 (赤・緑・青・アルファ)。
type Four<T> = [T; 4];


#[cfg(test)]
mod tests {
    use super::{Compare, Depths, Join, Merge, Mix, Pixels, Test, Weight, byte};

    /// よく使う混ぜ方の、透けない色と透明な色。
    #[test]
    fn uneven_mixes_keep_the_fraction() {
        let mix = |source: u32, target: u32| Mix { source: Weight::of(source).unwrap(), target: Weight::of(target).unwrap(), join: Join::Add };
        assert!(mix(9, 10).even(mix(7, 8)) && mix(3, 4).even(mix(5, 6)));
        assert!(!mix(5, 1).even(mix(1, 2)) && !mix(11, 2).even(mix(11, 2)));
        let paint = |color: Mix, alpha: Mix, source: [f32; 4]| {
            Merge { mixes: Some([color, alpha]), factor: [0.5; 4], mask: [true; 4], logic: None }.bytes(source, [10, 20, 30, 40])
        };
        // 0.3 の色は 8 ビットに丸めると 76 だが、丸めずに 0.5 を掛けると 38.25、0.302 なら 38.505 になる。
        assert_eq!(paint(mix(5, 1), mix(1, 2), [0.3, 0.302, 2.0, 0.5]), [38, 39, 128, 40]);
        assert_eq!(paint(mix(11, 2), mix(11, 2), [1.0, 0.0, 0.5, 0.9]), [225, 20, 138, 255]);
        assert_eq!(paint(mix(7, 8), mix(14, 15), [1.0, 0.0, 0.0, 1.0]), [48, 17, 25, 148]);
    }

    #[test]
    fn blend_words_are_the_measured_ones() {
        let mix = |source: u32, target: u32| Mix { source: Weight::of(source).unwrap(), target: Weight::of(target).unwrap(), join: Join::of(1).unwrap() };
        let merge = |mix: Mix| Merge { mixes: Some([mix; 2]), factor: [0.5; 4], mask: [true; 4], logic: None };
        let paint = |merge: Merge, source: [f32; 4]| merge.bytes(source, [10, 20, 30, 40]);
        let over = merge(mix(5, 6));
        assert_eq!(paint(over, [1.0, 0.0, 1.0, 1.0]), [255, 0, 255, 255]);
        assert_eq!(paint(over, [1.0, 0.0, 1.0, 0.0]), [10, 20, 30, 40]);
        assert_eq!(paint(merge(mix(2, 2)), [1.0, 0.0, 0.0, 1.0]), [255, 20, 30, 255]);
        let plain = Merge { mixes: None, factor: [0.0; 4], mask: [true, false, true, false], logic: None };
        assert_eq!(paint(plain, [f32::NAN, 1.0, 0.5, 1.0]), [0, 20, 128, 40]);
        assert!(!plain.replaces() && Merge { mask: [true; 4], ..plain }.replaces() && !over.replaces());
        assert_eq!([Weight::of(0), Weight::of(12), Weight::of(16), Weight::of(20)], [None; 4]);
        assert_eq!([0.0, 0.5 / 255.0, 1.5 / 255.0, 2.0].map(byte), [0, 0, 2, 255]);
    }

    /// 16 ビットの深さは、丸めた値どうしで比べて、丸めた値を書く。書かない試しと落ちる画素は変えない。
    #[test]
    fn short_depths_are_rounded_before_the_test() {
        assert_eq!([Depths::Single, Depths::Short].map(Depths::size), [8, 2]);
        let draw = |compare: Compare, writes: bool, depth: f32, old: u16| {
            let mut pixel = old.to_le_bytes();
            let drawn = Test { depth: Some((compare, writes)), stencil: None, depths: Depths::Short }.draw(depth, true, &mut pixel);
            (drawn, u16::from_le_bytes(pixel))
        };
        assert_eq!(draw(Compare::Less, true, 0.5, 0xFFFF), (true, 0x8000));
        // 0.5 と、0.5 に 1/65535 の三分の一を足した値は、同じ 0x8000 になる。
        assert_eq!(draw(Compare::Greater, true, 0.500_005, 0x8000), (false, 0x8000));
        assert_eq!(draw(Compare::Equal, true, 0.500_005, 0x8000), (true, 0x8000));
        assert_eq!(draw(Compare::Always, false, 0.0, 0x1234), (true, 0x1234));
        assert_eq!([-1.0, 1.0, 2.0].map(|depth| draw(Compare::Always, true, depth, 7).1), [0, 0xFFFF, 0xFFFF]);
        let mut short = [9];
        assert!(!Test { depth: None, stencil: None, depths: Depths::Short }.draw(0.0, true, &mut short));
    }

    /// 浮動小数の描く先への混ぜは、収めず、ZERO の項は +0、作った非数は負の非数 (guest/d3d11blendf.golden)。
    #[test]
    fn float_blending_keeps_the_measured_rules() {
        let mix = |source: u32, target: u32, join: u32| Mix { source: Weight::of(source).unwrap(), target: Weight::of(target).unwrap(), join: Join::of(join).unwrap() };
        let paint = |mix: Mix, source: [f32; 4], under: [f32; 4]| {
            let mut line: Vec<u8> = under.iter().flat_map(|part| part.to_le_bytes()).collect();
            Merge { mixes: Some([mix; 2]), factor: [2.0, -1.0, 0.25, 3.0], mask: [true; 4], logic: None }.pixel(Pixels::Singles, source.map(f32::to_bits), &mut line);
            line.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect::<Vec<_>>()
        };
        let words = |values: [f32; 4]| values.map(f32::to_bits).to_vec();
        assert_eq!(paint(mix(2, 2, 1), [1.5, -3.0, 0.5, 2.0], [1.0, 1.0, 1.0, 1.0]), words([2.5, -2.0, 1.5, 3.0]));
        // ZERO の項は、無限大を掛けても +0。
        assert_eq!(paint(mix(9, 1, 1), [1.0, 1.0, -1.0, 1.0], [f32::INFINITY, -0.0, 0.0, 1.0])[..2], [f32::INFINITY.to_bits(), 0]);
        assert_eq!(paint(mix(2, 2, 1), [f32::INFINITY, 0.0, 0.0, 0.0], [f32::NEG_INFINITY, 0.0, 0.0, 0.0])[0], 0xFFC0_0000);
        assert_eq!(paint(mix(14, 2, 1), [1.0, 1.0, 1.0, 1.0], [0.0; 4]), words([2.0, -1.0, 0.25, 3.0]));
        assert_eq!(paint(mix(2, 2, 4), [1.0, f32::NAN, -1.0, 1.0], [0.5, 2.0, f32::NAN, 1.0]), words([0.5, 2.0, -1.0, 1.0]));
        assert_eq!([Pixels::Single, Pixels::Coded(0x1A), Pixels::Rgba].map(Pixels::real), [Some(0x29), Some(0x1A), None]);
    }

    /// 半精度の描く先は、書く要素だけを切り捨てた語にする。
    #[test]
    fn half_targets_keep_the_masked_parts() {
        let mut line = [0x11; 8];
        let source = [1.0, 0.1, -2.0, 1.0e9].map(f32::to_bits);
        Merge { mixes: None, factor: [0.0; 4], mask: [true, false, true, true], logic: None }.pixel(Pixels::Halves, source, &mut line);
        assert_eq!(line, [0x00, 0x3C, 0x11, 0x11, 0x00, 0xC0, 0xFF, 0x7B]);
        let source = [0x7FC0_0000, 0xFFC0_0000, 0x7F80_0001, 0xFF80_0001];
        Merge { mixes: None, factor: [0.0; 4], mask: [true; 4], logic: None }.pixel(Pixels::Halves, source, &mut line);
        assert_eq!(line, [0xFF, 0x7F, 0xFF, 0xFF, 0xFF, 0x7F, 0xFF, 0xFF]);
    }

    #[test]
    fn logic_ops_are_the_measured_ones() {
        // 実機 (guest/d3d11logic.golden): 元 (53, 66, 0F, C3) と先 (35, 5A, F0, 0F) の 16 の演算。
        let measured: [u32; 16] = [
            0, 0xffff_ffff, 0xc30f_6653, 0x3cf0_99ac, 0x0ff0_5a35, 0xf00f_a5ca, 0x0300_4211, 0xfcff_bdee,
            0xcfff_7e77, 0x3000_8188, 0xccff_3c66, 0x3300_c399, 0xc00f_2442, 0x0cf0_1824, 0xf30f_e7db, 0x3ff0_dbbd,
        ];
        let target = [0x35, 0x5A, 0xF0, 0x0F];
        for (number, word) in (0..).zip(measured) {
            let merge = Merge { mixes: None, factor: [0.0; 4], mask: [true; 4], logic: super::LogicOp::of(number) };
            let mut line = target;
            merge.pixel(Pixels::Uints, [0x53, 0x66, 0x0F, 0xC3], &mut line);
            assert_eq!(u32::from_le_bytes(line), word, "{number}");
        }
        assert_eq!(super::LogicOp::of(16), None);
        let plain = Merge { mixes: None, factor: [0.0; 4], mask: [true; 4], logic: None };
        let mut line = target;
        plain.pixel(Pixels::Uints, [0x1FF, 0x100, 0xFFFF_FFFF, 7], &mut line);
        assert_eq!(line, [0xFF, 0xFF, 0xFF, 7]);
        let mut line = target;
        Merge { logic: super::LogicOp::of(2), ..plain }.pixel(Pixels::Uints, [0x1FF, 0x100, 0xFFFF_FFFF, 0x8000_0001], &mut line);
        assert_eq!(line, [0xFF, 0, 0xFF, 1]);
    }
}
