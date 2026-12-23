//! 絵の色から選ぶパレット (WICBitmapPaletteTypeMedianCut)。
//!
//! 全て Windows 実機 (guest/wicoptimal.golden) で測った。絵の透明度は見ない。
//! - 絵の色がパレットに全て入れば、初めて出た順の色そのもの。
//! - 入らなければ、三原色の上の 5 ビットずつの立方体を箱に分ける。どの升目も、画素の数に 1 を足した重みを持つ (絵に無い升目も 1)。
//!   箱の辺の長さと重みの積が最も大きい辺を、重みを付けた段の平均で切り、上の側をその場に、下の側を終わりに置く。色の数だけ分けたら
//!   重い順に並べ、箱ごとの段の平均を色にする。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::collections::BTreeSet;

use super::{Palette, Pixel};

/// 升目の数 (一辺 32 の立方体)。
const CELLS: usize = 1 << 15;
/// 一つの升目の重みの上限。
const HEAVIEST: u64 = 0x1F_FFFF;
/// 覚えておく色の数。これより多ければ、どのパレットにも入らない。
const MOST: usize = 257;

/// 絵の色の数え上げ。
#[derive(Clone, Debug)]
pub struct Census {
    /// 初めて出た順の色 (不透明)。[`MOST`] 色からは増やさない。
    colors: Vec<u32>,
    /// 出た色。
    seen: BTreeSet<u32>,
    /// 升目の重み (赤・緑・青の順)。
    cells: Vec<u64>,
}

/// 立方体の中の箱。
#[derive(Clone, Copy, Debug)]
struct Section {
    /// 辺ごとの始めの段 (赤・緑・青)。
    low: [u8; 3],
    /// 辺ごとの終わりの段 (含む)。
    high: [u8; 3],
    /// 中の升目の重みの和。
    weight: u64,
    /// 辺ごとの、段と重みの積の和。
    sums: [u64; 3],
}

/// 立方体の中の升目の番目。
///
/// # 契約
/// - 後: 段が 32 より小さければ、三つの段ごとに別の、[`CELLS`] より小さい番目 @kani(cells_are_apart)
///
/// 篩型で絞らない: 段はどの値でも (5 ビットだけを使う)
#[flux_rs::spec(fn(u8, u8, u8) -> usize)]
fn cell(red: u8, green: u8, blue: u8) -> usize {
    usize::from(red & 31) << 10 | usize::from(green & 31) << 5 | usize::from(blue & 31)
}

/// 箱の色の一つの成分: 重みを付けた段の平均 (切り捨て) を 8 ビットに広げた値。
///
/// # 契約
/// - 前: `sum` は `weight` の 31 倍まで @caller
/// - 後: 段の平均の 0〜31 を 0〜255 に広げた最も近い整数 @kani(levels_widen_to_bytes)
///
/// 篩型で絞らない: 重みはどの値でも (0 なら 0)
#[flux_rs::spec(fn(u64, u64) -> u8)]
fn mean(sum: u64, weight: u64) -> u8 {
    let level = sum.checked_div(weight).unwrap_or(0).min(31);
    let [byte, ..] = (level.wrapping_mul(255).wrapping_add(15) / 31).to_le_bytes();
    byte
}

impl Section {
    /// 切る辺と、その長さと重みの積。一つの升目だけの重みの箱は切らない。
    ///
    /// # 契約
    /// - 拒む: 重みが 1 か、どの辺も長さが 0 なら `None`
    /// - 後: 積の最も大きい辺 (同じなら赤・緑・青の順で先) @test(optimal_palettes_cut_the_heaviest_side)
    ///
    /// 篩型で絞らない: 箱はどれでも
    #[flux_rs::spec(fn(&Self) -> Option<(usize, u64)>)]
    fn longest(&self) -> Option<(usize, u64)> {
        if self.weight == 1 {
            return None;
        }
        let mut best = None;
        let mut most = 0;
        for (axis, (low, high)) in self.low.iter().zip(&self.high).enumerate() {
            let side = u64::from(high.saturating_sub(*low));
            let spread = side.saturating_mul(self.weight);
            if spread > most {
                most = spread;
                best = Some((axis, spread));
            }
        }
        best
    }

    /// 箱の色。
    ///
    /// # 契約
    /// - 後: 三つの成分が [`mean`] の、不透明な色 @test(optimal_palettes_cut_the_heaviest_side)
    ///
    /// 篩型で絞らない: 箱はどれでも
    #[flux_rs::spec(fn(&Self) -> u32)]
    fn color(&self) -> u32 {
        let [red, green, blue] = self.sums;
        u32::from_le_bytes([mean(blue, self.weight), mean(green, self.weight), mean(red, self.weight), u8::MAX])
    }
}

impl Default for Census {
    /// 何も数えていない数え上げ。
    ///
    /// # 契約
    /// - 後: 色が無く、どの升目の重みも 1 @test(optimal_palettes_hold_few_colors_as_they_are)
    fn default() -> Census {
        Census { colors: Vec::new(), seen: BTreeSet::new(), cells: vec![1; CELLS] }
    }
}

impl Census {
    /// 青・緑・赤・透明度の 1 バイトずつの画素の並びを数える。
    ///
    /// # 契約
    /// - 後: 画素の色と升目を数えた。4 バイトに満たない終わりは数えない @test(optimal_palettes_hold_few_colors_as_they_are) @test(optimal_palettes_cut_the_heaviest_side)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 全ての画素を受ける
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    pub fn count_row(&mut self, pixels: &[u8]) {
        let mut last = None;
        for &[blue, green, red, _] in pixels.as_chunks::<4>().0 {
            let pixel: Pixel = [blue, green, red, u8::MAX];
            let color = u32::from_le_bytes(pixel);
            if last != Some(color) && self.colors.len() < MOST && self.seen.insert(color) {
                self.colors.push(color);
            }
            last = Some(color);
            let at = cell(red >> 3, green >> 3, blue >> 3);
            if let Some(weight) = self.cells.get_mut(at) {
                *weight = weight.saturating_add(1).min(HEAVIEST);
            }
        }
    }

    /// `low` から `high` までの箱の重みを数える。
    ///
    /// # 契約
    /// - 後: 中の升目の重みの和と、辺ごとの段と重みの積の和 @test(optimal_palettes_cut_the_heaviest_side)
    ///
    /// 篩型で絞らない: 段はどの値でも (立方体の外の升目は無い)
    #[flux_rs::spec(fn(&Self, [u8; _], [u8; _]) -> Section)]
    fn section(&self, low: [u8; 3], high: [u8; 3]) -> Section {
        let mut weight = 0_u64;
        let mut sums = [0_u64; 3];
        for red in low[0]..=high[0].min(31) {
            for green in low[1]..=high[1].min(31) {
                let mut line = 0_u64;
                for blue in low[2]..=high[2].min(31) {
                    let held = self.cells.get(cell(red, green, blue)).copied().unwrap_or(0);
                    line = line.saturating_add(held);
                    sums[2] = sums[2].saturating_add(held.saturating_mul(u64::from(blue)));
                }
                weight = weight.saturating_add(line);
                sums[0] = sums[0].saturating_add(line.saturating_mul(u64::from(red)));
                sums[1] = sums[1].saturating_add(line.saturating_mul(u64::from(green)));
            }
        }
        Section { low, high, weight, sums }
    }

    /// 立方体を `most` 個までの箱に分ける。
    ///
    /// # 契約
    /// - 後: 重い順 (同じなら分けた順) の箱 @test(optimal_palettes_cut_the_heaviest_side)
    ///
    /// 篩型で絞らない: 数はどの値でも (切れる箱が無くなれば止める)
    #[flux_rs::spec(fn(&Self, usize) -> Vec<Section>)]
    fn sections(&self, most: usize) -> Vec<Section> {
        let mut cut = vec![self.section([0; 3], [31; 3])];
        while cut.len() < most {
            let mut chosen = None;
            let mut widest = 0;
            for (at, section) in cut.iter().enumerate() {
                if let Some((axis, spread)) = section.longest()
                    && spread > widest
                {
                    widest = spread;
                    chosen = Some((at, axis));
                }
            }
            let Some((at, axis)) = chosen else { break };
            let Some(whole) = cut.get_mut(at) else { break };
            let sum = whole.sums.get(axis).copied().unwrap_or(0);
            let [level, ..] = sum.checked_div(whole.weight).unwrap_or(0).to_le_bytes();
            let (mut top, mut low) = (whole.high, whole.low);
            if let Some(end) = top.get_mut(axis) {
                *end = level;
            }
            if let Some(start) = low.get_mut(axis) {
                *start = level.saturating_add(1);
            }
            let lower = self.section(whole.low, top);
            *whole = self.section(low, whole.high);
            cut.push(lower);
        }
        cut.sort_by_key(|section| Reverse(section.weight));
        cut
    }

    /// 数えた色から `count` 色までのパレットを選ぶ。`transparent` なら終わりに透明な黒を足す (`count` に含む)。
    ///
    /// # 契約
    /// - 拒む: 257 色以上になるなら `None`
    /// - 後: 数えた色が全て入れば初めて出た順の色、入らなければ立方体を分けた箱の色 @test(optimal_palettes_hold_few_colors_as_they_are) @test(optimal_palettes_cut_the_heaviest_side)
    ///
    /// 篩型で絞らない: 数はどの値でも (拒む)
    #[must_use]
    #[flux_rs::spec(fn(&Self, usize, bool) -> Option<Palette>)]
    pub fn palette(&self, count: usize, transparent: bool) -> Option<Palette> {
        let most = count.saturating_sub(usize::from(transparent));
        let mut colors = if self.colors.len() <= most {
            self.colors.clone()
        } else {
            let mut chosen = Vec::new();
            for section in self.sections(most) {
                chosen.push(section.color());
            }
            chosen
        };
        if transparent {
            colors.push(0);
        }
        Palette::custom(colors)
    }
}
