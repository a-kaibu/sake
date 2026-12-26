//! DXT1 から DXT5 の塊 (D3D9.TEX.DXT)。
//!
//! 色の端は 5・6・5 ビットを上の桁の繰り返しで 8 ビットへ広げ、間の色は 256 分の 171 と 85 (DXT1 の三色では半分) で混ぜて切り捨てる。DXT4・DXT5 の
//! アルファは七等分か五等分の、最も近い値。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::color::Rgba;

/// 4 × 4 画素の塊の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Block {
    /// 色だけで、透ける色を番号で選べる塊 (DXT1)。
    #[save(1)]
    Cut,
    /// 画素ごとに 4 ビットのアルファを持つ塊 (DXT2・DXT3)。
    #[save(2)]
    Listed,
    /// アルファも端の値の間で混ぜる塊 (DXT4・DXT5)。
    #[save(3)]
    Mixed,
}

impl Block {
    /// 一つの塊のバイト数。
    ///
    /// # 契約
    /// - 後: 色の 8 バイトと、あればアルファの 8 バイト @kani(fixed3d_block_texels)
    #[must_use]
    pub(crate) const fn size(self) -> usize {
        match self {
            Block::Cut => 8,
            Block::Listed | Block::Mixed => 16,
        }
    }
}

/// 5・6・5 ビットの色 `word` の 8 ビットの赤・緑・青。
///
/// # 契約
/// - 後: 段ごとに、上の桁を下に繰り返した値 @kani(fixed3d_blocks)
///
/// 篩型で絞らない: 語はどの値でも (桁を取り出すだけ)
pub(super) fn widened(word: u16) -> [u32; 3] {
    let word = u32::from(word);
    let five = |value: u32| value << 3 | value >> 2;
    let green = word >> 5 & 63;
    [five(word >> 11 & 31), green << 2 | green >> 4, five(word & 31)]
}

/// 端の値 `a` と `b` の間の、番号 `index` の色の値。`four` なら四色の塊。
///
/// # 契約
/// - 後: 0 は `a`、1 は `b`。四色なら 2 と 3 は三分の一ずつ、三色なら 2 は半分で 3 は 0 @kani(fixed3d_blocks)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
pub(super) const fn mixed(index: u32, four: bool, a: u32, b: u32) -> u32 {
    match (index, four) {
        (0, _) => a,
        (1, _) => b,
        (2, true) => a.wrapping_mul(171).wrapping_add(b.wrapping_mul(85)) >> 8,
        (3, true) => a.wrapping_mul(85).wrapping_add(b.wrapping_mul(171)) >> 8,
        (2, false) => a.wrapping_add(b) >> 1,
        _ => 0,
    }
}

/// 端のアルファ `a` と `b` の間の、番号 `index` (0 から 7) の値。
///
/// # 契約
/// - 後: 0 は `a`、1 は `b`。`a` が大きければ 2 からは七等分、他は五等分で 6 は 0、7 は 255。どれも最も近い値 @kani(fixed3d_blocks)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
pub(super) fn mixed_alpha(index: u32, a: u32, b: u32) -> u32 {
    let parts: u32 = if a > b { 7 } else { 5 };
    match index {
        0 => a,
        1 => b,
        6 if parts == 5 => 0,
        7 if parts == 5 => 255,
        _ => {
            let far = index.saturating_sub(1);
            let near = parts.saturating_sub(far);
            near.saturating_mul(a).saturating_add(far.saturating_mul(b)).saturating_add(parts / 2).checked_div(parts).absent(Absent::DividedByZero, 0)
        }
    }
}

/// 種類 `kind` の塊 `raw` の `at` 番目 (行ごとに 0 から 15) の画素。
///
/// # 契約
/// - 拒む: 塊のバイトが足りなければ `None`
/// - 後: 赤・緑・青・アルファ @test(sake::guests d3d8scene::the_default_host_matches_windows) @kani(fixed3d_block_texels)
///
/// 篩型で絞らない: 塊はどの値でも (桁を取り出すだけ)
pub(crate) fn texel(kind: Block, raw: &[u8], at: u32) -> Option<Rgba<u8>> {
    let (alphas, colors) = if kind == Block::Cut { (None, raw.first_chunk::<8>()?) } else { (Some(raw.first_chunk::<8>()?), raw.get(8..)?.first_chunk::<8>()?) };
    let [a0, a1, b0, b1, i0, i1, i2, i3] = *colors;
    let (first, second) = (u16::from_le_bytes([a0, a1]), u16::from_le_bytes([b0, b1]));
    let index = u32::from_le_bytes([i0, i1, i2, i3]).unbounded_shr(at.saturating_mul(2)) & 3;
    let four = kind != Block::Cut || first > second;
    let ([r0, g0, b0], [r1, g1, b1]) = (widened(first), widened(second));
    let alpha = match alphas {
        None if !four && index == 3 => 0,
        None => 255,
        Some(bytes) if kind == Block::Listed => u64::from_le_bytes(*bytes).unbounded_shr(at.saturating_mul(4)).to_le_bytes().first().map(|low| u32::from(low & 15)).absent(Absent::Empty, 0).saturating_mul(17),
        Some(bytes) => {
            let [a, b, c0, c1, c2, c3, c4, c5] = *bytes;
            let codes = u64::from_le_bytes([c0, c1, c2, c3, c4, c5, 0, 0]).unbounded_shr(at.saturating_mul(3));
            mixed_alpha(codes.to_le_bytes().first().map(|low| u32::from(low & 7)).absent(Absent::Empty, 0), u32::from(a), u32::from(b))
        }
    };
    Some([mixed(index, four, r0, r1), mixed(index, four, g0, g1), mixed(index, four, b0, b1), alpha].map(|value| value.to_le_bytes()[0]))
}
