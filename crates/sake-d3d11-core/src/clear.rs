//! 塗りつぶす面と、塗る値。

use super::resource::Subresource;
use super::resource::Resource;
use super::unit::unit;
use super::view::{Dimension, Role, View};
use sake_raster::shading::paint::Slab;
use sake_raster::texel::encode::{Cleared, color, depth, stencil, whole};
use sake_save::Save;

/// 塗る面を選ぶ旗: 深さとステンシル (D3D11_CLEAR_DEPTH・D3D11_CLEAR_STENCIL)。
pub const DEPTH: u32 = 1;

/// [`DEPTH`] の次の旗。
pub const STENCIL: u32 = 2;

/// 面の一行の画素の上限 ([`Slab::width`] に収まる数)。
const WIDEST: u32 = 0xFFFF;

/// 見え方の見る一つの面。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Sheet {
    /// 中身の中の、最初の行の先頭。
    #[save(1)]
    pub start: u32,
    /// 行の歩幅。
    #[save(2)]
    pub pitch: u32,
    /// 行の数。
    #[save(3)]
    pub height: u32,
    /// 一行の画素の数。
    #[save(4)]
    pub width: u32,
}

impl Sheet {
    /// 一画素が `pixel` バイトの面の、四角 `rect` (左・上・右・下) の中。
    ///
    /// # 契約
    /// - 拒む: 面と重ならないか、空か逆さの四角は `None`
    /// - 後: 面の端で切った四角の画素だけの面 @test(sake::guests d3d11rects::the_default_host_matches_windows) @kani(d3d11_cut_sheets)
    ///
    /// 篩型で絞らない: 四角はどの値でも (面の端で切る)
    #[must_use]
    pub fn cut(self, pixel: u32, rect: [i32; 4]) -> Option<Self> {
        let [left, top, right, bottom] = rect;
        let clip = |low: i32, high: i32, edge: u32| {
            let low = low.max(0).cast_unsigned();
            let long = high.max(0).cast_unsigned().min(edge).checked_sub(low)?;
            (long != 0).then_some((low, long))
        };
        let ((x, width), (y, height)) = clip(left, right, self.width).zip(clip(top, bottom, self.height))?;
        let start = y.checked_mul(self.pitch)?.checked_add(x.checked_mul(pixel)?)?.checked_add(self.start)?;
        Some(Self { start, height, width, ..self })
    }

    /// 一画素が `pixel` バイトの面を、[`WIDEST`] 画素までの幅の面に分ける。
    ///
    /// # 契約
    /// - 拒む: 16 ビットに収まらない高さか、位置があふれれば `None`
    /// - 後: 左から並べると元の面になる @test(sake::guests d3d11clears::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 面はどの値でも (あふれは拒む)
    #[must_use]
    fn slabs(self, pixel: u32) -> Option<Vec<Slab>> {
        let (row, height) = (usize::try_from(self.pitch).ok()?, u16::try_from(self.height).ok()?);
        let mut made = Vec::new();
        let mut at = 0u32;
        while at < self.width {
            let wide = self.width.saturating_sub(at).min(WIDEST);
            let offset = usize::try_from(at.checked_mul(pixel)?.checked_add(self.start)?).ok()?;
            made.push(Slab { offset, row, width: u16::try_from(wide).ok()?, height });
            at = at.checked_add(wide)?;
        }
        Some(made)
    }
}

/// 面 `sheets` を一画素 `pixel` バイトで塗るときの、塗る面と、塗る行のバイト数の和。
///
/// # 契約
/// - 拒む: 面が 16 ビットの高さに収まらないか、位置があふれれば `None`
/// - 後: 面の順に、幅を [`Slab`] に収まるよう分けたもの @test(sake::guests d3d11clears::the_default_host_matches_windows)
///
/// 篩型で絞らない: 面はどの値でも (あふれは拒む)
#[must_use]
pub fn surfaces(sheets: &[Sheet], pixel: u32) -> Option<(Vec<Slab>, u64)> {
    let painted = |sheet: &Sheet| u64::from(sheet.pitch).saturating_mul(u64::from(sheet.height));
    let mut found = Vec::new();
    for sheet in sheets {
        found.extend(sheet.slabs(pixel)?);
    }
    Some((found, sheets.iter().map(painted).fold(0, u64::saturating_add)))
}

/// 見え方 `view` の見る面。
///
/// # 契約
/// - 拒む: 番が無いか、位置があふれれば `None`
/// - 後: 段の面を、3D のテクスチャは奥行き、他は枚の順に並べる。バッファは見える要素を一行に並べ、語の並びとして見えるものは 4 バイトを一画素と数える @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11buffers::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[must_use]
pub fn planes<M, R: Copy + PartialEq>(resource: &Resource<M>, view: &View<R>) -> Option<Vec<Sheet>> {
    let ((mip, _), (first, count)) = (view.range.mips, view.range.slices);
    if view.dimension == Dimension::Elements {
        let bytes = if view.format == 0 { *resource.desc.last()? } else { unit(view.format)?.bytes };
        let (start, length) = first.checked_mul(bytes).zip(count.checked_mul(bytes))?;
        let pixel = if view.words() { 4 } else { bytes };
        return Some(vec![Sheet { start, pitch: length, height: 1, width: length.checked_div(pixel)? }]);
    }
    let mut found = Vec::new();
    for at in first..first.saturating_add(count) {
        let (slice, z) = if view.dimension == Dimension::Volume { (0, at) } else { (at, 0) };
        let part = resource.at(Subresource { level: mip, slice })?;
        let start = part.level.slice.checked_mul(z).and_then(|z| part.offset.checked_add(z))?;
        let [width, height, _] = part.level.size;
        found.push(Sheet { start, pitch: part.level.row, height, width });
    }
    Some(found)
}

/// 種類 `role`・形 `format` の見え方を、ClearView が四つの値 `values` で塗る一画素と、書くビットの覆い。
///
/// # 契約
/// - 拒む: 測っていない形は `None`
/// - 後: 深さは最初の値 (整数の形では 0 から 1 に止める)、ステンシルは二つ目の値。語の並びとして見えるものは、最初の値の小数を捨てた符号の無い整数。他は色の値 @test(sake::guests d3d11rects::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (全ての語で定まる)
#[must_use]
pub fn shade(role: Role, format: u32, words: bool, values: [u32; 4]) -> Option<(Vec<u8>, Vec<u8>)> {
    let [first, second, ..] = values;
    if role == Role::Depth {
        return depth(format, Cleared { flags: DEPTH | STENCIL, depth: first, stencil: stencil(second) });
    }
    let pixel = if words { whole(first).to_le_bytes().to_vec() } else { color(format, values)? };
    let mask = vec![0xFF; pixel.len()];
    Some((pixel, mask))
}

#[cfg(test)]
mod tests;
