//! 資源の中身を写す・まとめる命令の、範囲と旗と、行の位置。

use super::formats::support;
use super::resource::{Part, Resource, Usage};
use super::unit::{Block, Unit, family};

/// 画素の範囲: 先頭と寸法。
pub type Region = ([u32; 3], [u32; 3]);

/// 箱 (D3D11_BOX の語) の範囲。
///
/// # 契約
/// - 拒む: 空か逆さなら `None`
/// - 後: 左上手前の角と、右下奥までの寸法 @test(sake::guests d3d11use::the_default_host_matches_windows) @kani(d3d11_boxes)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub const fn region(corners: [u32; 6]) -> Option<Region> {
    let [left, top, front, right, bottom, back] = corners;
    if left < right && top < bottom && front < back {
        Some(([left, top, front], [right.wrapping_sub(left), bottom.wrapping_sub(top), back.wrapping_sub(front)]))
    } else {
        None
    }
}

/// 範囲 `region` が寸法 `size` の中にあり、単位の境に揃うか (右と下の端は、寸法の端でも良い)。
///
/// # 契約
/// - 後: どの辺も寸法を超えず、先頭が単位の倍数で、終わりが単位の倍数か寸法の端なら真 @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// 篩型で絞らない: 寸法はどの値でも (あふれは偽)
#[must_use]
pub fn inside((from, extent): Region, size: [u32; 3], block: Block) -> bool {
    let [_, _, deep] = size;
    let [wide, high] = block.edges();
    let steps = [wide, high, 1];
    let fits = from.iter().zip(extent).zip(size.iter().zip(steps)).all(|((from, extent), (size, step))| {
        // 単位より小さい段は単位の区画で数える。
        let whole = size.next_multiple_of(step);
        from.checked_add(extent).is_some_and(|end| end <= whole && (end.is_multiple_of(step) || end == *size)) && from.is_multiple_of(step)
    });
    fits && deep > 0
}

/// 旗 D3D11_COPY_NO_OVERWRITE。
const NO_OVERWRITE: u32 = 1;

/// 旗 D3D11_COPY_DISCARD。
const DISCARD: u32 = 2;

/// 旗 D3D11_COPY_TILEABLE。
const TILEABLE: u32 = 4;

/// CopySubresourceRegion1 が旗 `flags` を受けるか。
///
/// # 契約
/// - 後: NO_OVERWRITE と DISCARD の両方でなく、TILEABLE の他の旗も無ければ真 @test(sake::guests d3d11copies::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (全ての語で定まる)
#[must_use]
pub const fn copies(flags: u32) -> bool {
    flags & !(NO_OVERWRITE | DISCARD | TILEABLE) == 0 && flags & (NO_OVERWRITE | DISCARD) != NO_OVERWRITE | DISCARD
}

/// UpdateSubresource1 が旗 `flags` を受けるか。
///
/// # 契約
/// - 後: 旗が無いか、NO_OVERWRITE か DISCARD の一つだけなら真 @test(sake::guests d3d11copies::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (全ての語で定まる)
#[must_use]
pub const fn updates(flags: u32) -> bool {
    matches!(flags, 0 | NO_OVERWRITE | DISCARD)
}

/// 定数のバッファの、箱の範囲 `region` を旗 `flags` で書き換えられるか。
///
/// # 契約
/// - 後: 旗があり、箱の両端が定数一つ (16 バイト) の境に揃うなら真 @test(sake::guests d3d11copies::the_default_host_matches_windows)
///
/// 篩型で絞らない: 範囲と旗はどの値でも (全ての語で定まる)
#[must_use]
pub const fn constants(([left, _, _], [width, _, _]): Region, flags: u32) -> bool {
    flags != 0 && left.is_multiple_of(16) && width.is_multiple_of(16)
}

/// 位置の歩幅。
#[derive(Clone, Copy, Debug)]
pub struct Strides {
    /// 次の行まで。
    pub row: u32,
    /// 次の面まで。
    pub slice: u32,
}

/// 行と面の数。
#[derive(Clone, Copy, Debug)]
pub struct Count {
    /// 一つの面の行の数。
    pub high: u32,
    /// 面の数。
    pub deep: u32,
}

/// 行 `high` 本と面 `deep` 枚の、行ごとの位置。先頭が `first` で、行の歩幅が `row`、面の歩幅が `slice`。
///
/// # 契約
/// - 拒む: 位置が 32 ビットに収まらなければ `None`
/// - 後: 面・行の順の位置 (歩幅 0 は同じ行を繰り返す) @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// 篩型で絞らない: 歩幅と数はどの値でも (あふれは拒む)
#[must_use]
pub fn starts(first: u32, strides: Strides, count: Count) -> Option<Vec<u32>> {
    let (Strides { row, slice }, Count { high, deep }) = (strides, count);
    let start = |z: u32, y: u32| first.checked_add(z.checked_mul(slice)?)?.checked_add(y.checked_mul(row)?);
    (0..deep).flat_map(|z| (0..high).map(move |y| start(z, y))).collect()
}

/// 範囲の一行のバイト数・行の数・面の数。
#[must_use]
pub fn rows(unit: Unit, extent: [u32; 3]) -> Option<(u32, u32, u32)> {
    let [width, height, depth] = extent;
    Some((unit.across(width).checked_mul(unit.bytes)?, unit.down(height), depth))
}

/// 番 `part` の中の範囲の、行ごとの位置と、一行のバイト数。
///
/// # 契約
/// - 拒む: 位置が 32 ビットに収まらなければ `None`
/// - 後: 面・行の順の、資源の中の位置 @test(sake::guests d3d11use::the_default_host_matches_windows)
///
/// 篩型で絞らない: 範囲はどの値でも (段の中かは [`inside`] が確かめる)
#[must_use]
pub fn lines(unit: Unit, part: Part, (from, extent): Region) -> Option<(Vec<u32>, u32)> {
    let [x, y, z] = from;
    let (len, high, deep) = rows(unit, extent)?;
    let (row, slice) = (part.level.row, part.level.slice);
    let first = part.offset.checked_add(z.checked_mul(slice)?)?.checked_add(unit.down(y).checked_mul(row)?)?.checked_add(unit.across(x).checked_mul(unit.bytes)?)?;
    Some((starts(first, Strides { row, slice }, Count { high, deep })?, len))
}

/// 二つの資源の画素を写せるか (同じ次元で、同じ仲間の形)。
///
/// # 契約
/// - 後: 次元と仲間が同じなら真 @test(sake::guests d3d11use::the_default_host_matches_windows)
#[must_use]
pub fn alike<M>(to: &Resource<M>, from: &Resource<M>) -> bool {
    to.shape == from.shape && family(to.format) == family(from.format)
}

/// 資源の全体を写せるか (CopyResource)。
///
/// # 契約
/// - 後: 次元・仲間・枚の数・標本の数と、段の寸法が全て同じなら真 @test(sake::guests d3d11use::the_default_host_matches_windows)
#[must_use]
pub fn twins<M>(to: &Resource<M>, from: &Resource<M>) -> bool {
    let sizes = |resource: &Resource<M>| resource.levels.iter().map(|level| level.size).collect::<Vec<_>>();
    alike(to, from) && to.array == from.array && to.samples == from.samples && sizes(to) == sizes(from)
}

/// D3D11_FORMAT_SUPPORT_MULTISAMPLE_RESOLVE。
const RESOLVES: u32 = 0x4_0000;

/// 資源 `from` を `to` へ、形 `format` としてまとめられるか。
///
/// # 契約
/// - 後: まとめられる形で、両方の資源と同じ仲間で、写し先が DEFAULT の一つの標本の面なら真 @test(sake::guests d3d11resolve::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[must_use]
pub fn resolves<M>(to: &Resource<M>, from: &Resource<M>, format: u32) -> bool {
    let group = family(format);
    support(format) & RESOLVES != 0 && family(to.format) == group && family(from.format) == group && to.usage == Usage::Default && to.samples == 1
}

#[cfg(test)]
mod tests;
