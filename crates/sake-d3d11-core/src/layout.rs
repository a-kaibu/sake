//! 資源の中身の置き方: 段と枚ごとの位置と歩幅。
//!
//! 実機 (guest/d3d11swap.golden・guest/d3d11use.golden): 行の歩幅は 4 の倍数、面の歩幅は枚が二つ以上なら 16 の倍数、
//! 段はどれも 16 の倍数の位置から始まり、一つの段の全ての枚が続いて並ぶ。

use sake_num::{Absent, OrAbsent as _};
use super::unit::Unit;
use sake_save::Save;

/// 一つの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Level {
    /// 最初の枚の先頭。
    #[save(1)]
    pub offset: u32,
    /// 行の歩幅。
    #[save(2)]
    pub row: u32,
    /// 面 (枚と奥行き) の歩幅。
    #[save(3)]
    pub slice: u32,
    /// 幅・高さ・奥行き (画素)。
    #[save(4)]
    pub size: [u32; 3],
}

impl Level {
    /// 奥行き `deep` の面の並びのバイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットを越えれば `None`
    /// - 後: 面の歩幅と奥行きの積 @test(a_volume_takes_one_slice_per_depth)
    ///
    /// 篩型で絞らない: どの奥行きでも定まる
    #[must_use]
    pub const fn bytes(self, deep: u32) -> Option<u32> {
        self.slice.checked_mul(deep)
    }
}

/// 切り上げる先の倍数の刻み。
#[derive(Clone, Copy, Debug)]
pub struct Multiple(pub u32);

/// `value` を `to` の倍数に切り上げる。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: `value` 以上の最小の倍数 @kani(d3d11_layout_rounds)
///
/// 篩型で絞らない: 値はどの値でも (割って掛けるだけ)
#[must_use]
pub const fn round(value: u32, to: Multiple) -> Option<u32> {
    value.checked_next_multiple_of(to.0)
}

/// 段 `level` の寸法 (どの辺も 1 より小さくならない)。
///
/// # 契約
/// - 後: 各辺を 2 で `level` 度割った値と 1 の大きい方 @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 寸法と段はどの値でも (右へずらすだけ)
#[must_use]
pub fn shrunk(size: [u32; 3], level: u32) -> [u32; 3] {
    let [width, height, depth] = size;
    let half = |edge: u32| edge.checked_shr(level).absent(Absent::OutOfRange, 0).max(1);
    [half(width), half(height), half(depth)]
}

/// 資源の段と枚の並び。
#[derive(Clone, Copy, Debug)]
pub struct Chain {
    /// 0 の段の寸法。
    pub size: [u32; 3],
    /// 段の数。
    pub mips: u32,
    /// 枚の数。
    pub array: u32,
}

/// 並び `chain` の資源の、段の並びと全体のバイト数。
///
/// # 契約
/// - 拒む: 全体が 32 ビットに収まらなければ `None`
/// - 後: 行の歩幅は 4 の倍数、枚が二つ以上なら面の歩幅は 16 の倍数、段の先頭は 16 の倍数 @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 寸法と数はどの値でも (あふれは拒む)
#[must_use]
pub fn layout(unit: Unit, chain: Chain) -> Option<(Vec<Level>, u32)> {
    let Chain { size, mips, array } = chain;
    let mut levels = Vec::new();
    let mut offset = 0u32;
    for level in 0..mips {
        let edges = shrunk(size, level);
        let [width, height, depth] = edges;
        let row = round(unit.across(width).checked_mul(unit.bytes)?, Multiple(4))?;
        let plane = row.checked_mul(unit.down(height))?;
        let slice = if array > 1 { round(plane, Multiple(16))? } else { plane };
        levels.push(Level { offset, row, slice, size: edges });
        let planes = depth.checked_mul(array)?;
        offset = round(offset.checked_add(slice.checked_mul(planes)?)?, Multiple(16))?;
    }
    Some((levels, offset))
}

#[cfg(test)]
mod tests;
