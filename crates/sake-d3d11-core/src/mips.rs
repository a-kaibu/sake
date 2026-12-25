//! 縮小した段を作る順。

use super::layout::Level;
use sake_raster::texel::shrink::Grid;

/// 見える段の数 `levels` の枚 `slice` の段 `level` の、資源の中の番。
///
/// # 契約
/// - 拒む: 資源の段の数 `all` の枚の最初の段になる番と、あふれる番は `None`
/// - 後: `slice * levels + level` @kani(d3d11_mip_step)
///
/// 篩型で絞らない: 番号はどの値でも (あふれる番も拒む)
#[must_use]
pub fn step(all: u32, levels: u32, (slice, level): (u32, u32)) -> Option<u32> {
    let to = slice.checked_mul(levels)?.checked_add(level)?;
    (to.checked_rem(all)? != 0).then_some(to)
}

/// 見え方の段 `mips` と枚 `slices` (最初と数) から、縮める先の番 (元はその一つ前の番) を作る順に並べる。
///
/// # 契約
/// - 拒む: 先が、段の数 `all` の資源の枚の最初の段になる番があれば `None` (実機は一つ前の番の 1 画素の段の外の記憶を読む)
/// - 後: 実機は枚と段の終わりに数を使い、番を見える段の数の倍数で数える。最初の枚から枚の数の手前までの、最初の段の次から段の数の手前まで @test(sake::guests d3d11mips::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (あふれる番も拒む)
#[must_use]
pub fn steps(all: u32, (top, levels): (u32, u32), (first, slices): (u32, u32)) -> Option<Vec<u32>> {
    let mut found = Vec::new();
    for slice in first..slices {
        for level in top.saturating_add(1)..levels {
            found.push(step(all, levels, (slice, level))?);
        }
    }
    Some(found)
}

/// 段 `level` の画素の並び。
#[must_use]
pub const fn grid(level: Level) -> Grid {
    Grid { row: level.row, slice: level.slice, size: level.size }
}

#[cfg(test)]
mod tests;
