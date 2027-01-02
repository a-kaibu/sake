//! DirectDraw の面の画素の規則: 塗りつぶし、転送 (拡大と縮小、転送元の
//! 色のキー)。
//!
//! ここはゲストのメモリに触れない。呼び出し側が面のメモリから行の帯を読み、ここで画素を書き換え、
//! 書き戻す。規則は Windows 実機の出力 (guest/ddraw.golden) で確かめる。

mod work;

use self::work::Work;

mod transfer;

#[cfg(test)]
mod tests;

pub use self::transfer::{Within, within, Transfer, Means, Source};

use sake_num::{Absent, OrAbsent as _};

use super::plane::{Format, Plane, Rect};
use super::tint::{Key, Tint};
use crate::geom::Point;


/// 面の中の矩形 `rect` を生の値 `raw` で塗る (DDBLT_COLORFILL)。値の形式のビットだけをそのまま画素に書く。
///
/// # 契約
/// - 拒む: 矩形が空か面の外にはみ出すか、バイト列が面より短ければ `None` @test(transfers_refuse_what_they_cannot_do)
/// - 後: 矩形の中の画素だけを値の形式のビットにし、ほかのバイトを変えない @test(fills_change_only_the_rectangle)
pub fn fill(bytes: &mut [u8], plane: Plane, rect: Rect, raw: u32) -> Option<()> {
    let word = raw.to_le_bytes();
    let pixel = usize::try_from(plane.format().bytes()).ok()?;
    let texel = word.get(..pixel)?;
    let (starts, length) = rows_of(plane, rect)?;
    for at in starts {
        let at = at?;
        for cell in bytes.get_mut(at..at.checked_add(length)?)?.chunks_mut(pixel) {
            cell.copy_from_slice(texel);
        }
    }
    Some(())
}

/// 矩形の行ごとの始まりの位置 (位置を求められない行は `None`)。[`rows_of`] が作る。
#[derive(Clone, Copy, Debug)]
pub struct Rows {
    /// 面の並び。
    plane: Plane,
    /// 矩形の左の画素。
    left: u32,
    /// 次に答える行。
    next: u32,
    /// 最後の行の次。
    end: u32,
}

impl Iterator for Rows {
    type Item = Option<usize>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.next >= self.end {
            return None;
        }
        let at = self.plane.offset(Point { x: self.left, y: self.next });
        self.next = self.next.saturating_add(1);
        Some(match at {
            Some(at) => usize::try_from(at).ok(),
            None => None,
        })
    }
}

/// 面の中の矩形 `rect` の行ごとの始まりの位置と、行のバイト数。矩形が空か面の外にはみ出すなら `None`。
#[must_use]
pub fn rows_of(plane: Plane, rect: Rect) -> Option<(Rows, usize)> {
    if !plane.contains(rect) {
        return None;
    }
    let length = usize::try_from(rect.width()?.checked_mul(plane.format().bytes())?).ok()?;
    let left = u32::try_from(rect.left).ok()?;
    let next = u32::try_from(rect.top).ok()?;
    let end = u32::try_from(rect.bottom).ok()?;
    Some((Rows { plane, left, next, end }, length))
}

/// 画素に書く値と、書く桁。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Masked {
    /// 値。
    pub value: u32,
    /// 書く桁。
    pub mask: u32,
}

/// 面の中の矩形 `rect` の画素の、`with` の桁だけを値にする (深度とステンシルの消去)。
///
/// # 契約
/// - 拒む: 矩形が空か面の外にはみ出すか、バイト列が面より短ければ `None` @test(masked_fills_keep_the_other_bits)
/// - 後: 矩形の中の画素の、桁の外のビットと、ほかのバイトを変えない @test(masked_fills_keep_the_other_bits)
pub fn fill_masked(bytes: &mut [u8], plane: Plane, rect: Rect, with: Masked) -> Option<()> {
    let (value, mask) = (with.value.to_le_bytes(), with.mask.to_le_bytes());
    let pixel = usize::try_from(plane.format().bytes()).ok()?;
    let (starts, length) = rows_of(plane, rect)?;
    for at in starts {
        let at = at?;
        for (index, old) in bytes.get_mut(at..at.checked_add(length)?)?.iter_mut().enumerate() {
            let place = index.checked_rem(pixel)?;
            let (value, mask) = (*value.get(place)?, *mask.get(place)?);
            *old = (*old & !mask) | (value & mask);
        }
    }
    Some(())
}

/// 画素のまとまり (DXT のブロックか YUV の組) のバイトを、矩形 `from` から同じ大きさの矩形 `to` へ写す。
///
/// # 契約
/// - 後: 矩形のまとまりのバイトを写した @test(sake::guests ddblocks::the_default_host_matches_windows) @test(sake::guests ddloadxt::the_default_host_matches_windows)
pub fn copy_units(dst: &mut [u8], plane: Plane, to: Rect, src: &[u8], source: Plane, from: Rect) -> Option<()> {
    if from.size() != to.size() || plane.format() != source.format() || !plane.contains(to) || !source.contains(from) {
        return None;
    }
    let (width, height) = from.size();
    let length = usize::try_from(plane.format().row(width)?).ok()?;
    let [left, top, into, down] = [from.left, from.top, to.left, to.top].map(u32::try_from);
    let (left, top, into, down) = (left.ok()?, top.ok()?, into.ok()?, down.ok()?);
    let unit = plane.format().unit();
    // 幅がまとまりの途中で終われるのは、源の右の端だけ (4 画素より細いミップマップの段)。行き先にはまとまりを丸ごと写す。
    let ended = width.is_multiple_of(unit.width) || left.checked_add(width)? == source.width();
    if !ended || [left, into].iter().any(|across| !across.is_multiple_of(unit.width)) || [top, down].iter().any(|row| !row.is_multiple_of(unit.height)) {
        return None;
    }
    let step = usize::try_from(unit.height).ok()?;
    for y in (0..height).step_by(step) {
        let read = usize::try_from(source.offset(Point { x: left, y: top.checked_add(y)? })?).ok()?;
        let write = usize::try_from(plane.offset(Point { x: into, y: down.checked_add(y)? })?).ok()?;
        dst.get_mut(write..write.checked_add(length)?)?.copy_from_slice(src.get(read..read.checked_add(length)?)?);
    }
    Some(())
}

/// 拡大か縮小の、転送先の番号から転送元の番号への写像の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    /// 8・16・32 ビットの横。
    Across,
    /// 8・16・32 ビットの縦。拡大の誤差の始まりだけが横と違う。
    Down,
    /// 24 ビットの面、鏡映、重なる面の中の拡大と縮小: i×元÷先 の切り捨て。
    Floor,
    /// 表示装置。拡大は両端の画素の真ん中を合わせ、縮小は画素の真ん中のある画素を採る。真ん中が境にちょうど当たれば、
    /// 縮小の比が整数なら後、ほかは前の画素 (実機: guest/ddscale.golden)。
    Device,
    /// 表示装置が A4R4G4B4 から別の形式へ写すとき。境に当たれば後の画素 (実機: guest/ddscale.golden)。
    DeviceAlpha,
    /// 表示装置の、一つの面の中の重なる縦の拡大。横も縦も、最後の画素だけが一つ前の画素から来る (実機: guest/ddwithin.golden)。
    DeviceOver,
    /// 画素の真ん中のある画素。真ん中が境にちょうど当たれば前の画素 (実機: guest/ddprimary.golden)。
    Middle,
}

/// 転送元と転送先の、一方の向きの大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Along {
    /// 転送元。
    pub from: u32,
    /// 転送先。
    pub to: u32,
}

/// 拡大か縮小の写像。転送先の番号 `i` の画素が、転送元のどの画素から来るか。
///
/// 実機の規則 (kikizake dd8 の stretchx・stretchy: 1 から 9 画素を 1 から 20 画素へ、全ての形式):
/// 誤差を e として (e + i×元) ÷ 先 の切り捨て。e は、等倍と [`Scale::Floor`] なら 0、拡大なら横は
/// (元−1)÷2・縦は 元÷2、縮小なら ((元÷先)÷2)×先 + 先÷2 (どの割り算も切り捨て)。
///
/// # 契約
/// - 拒む: どちらかが 0 か、`i` が転送先の大きさ以上なら `None`。[`Scale::DeviceOver`] で転送元が 1 画素なら `None` @test(transfers_refuse_what_they_cannot_do)
/// - 後: 転送元の画素の番号 (転送元の大きさより小さい)。等倍なら `i` @kani(ddraw_scaled_pixels_stay_in_the_source) @test(transfers_repeat_pixels)
#[must_use]
pub fn scale_index(scale: Scale, Along { from, to }: Along, i: u32) -> Option<u32> {
    if i >= to {
        return None;
    }
    let last = from.checked_sub(1)?;
    if from == to {
        return Some(i);
    }
    let error = match scale {
        Scale::Floor => 0,
        Scale::Across if from < to => last.checked_div(2)?,
        Scale::Down if from < to => from.checked_div(2)?,
        Scale::Device => return device_index(from, to, i, false),
        Scale::DeviceAlpha => return device_index(from, to, i, true),
        Scale::DeviceOver => {
            let index = device_index(from, to, i, false)?;
            return if index == last { index.checked_sub(1) } else { Some(index) };
        }
        Scale::Middle => {
            let middle = u64::from(i).checked_mul(2)?.checked_add(1)?.checked_mul(u64::from(from))?;
            let index = middle.checked_sub(1)?.checked_div(u64::from(to).checked_mul(2)?)?;
            return Some(u32::try_from(index).ok()?.min(last));
        }
        Scale::Across | Scale::Down => from.checked_div(to)?.checked_div(2)?.checked_mul(to)?.checked_add(to.checked_div(2)?)?,
    };
    let index = u64::from(i).checked_mul(u64::from(from))?.checked_add(u64::from(error))?.checked_div(u64::from(to))?;
    Some(u32::try_from(index).ok()?.min(last))
}

/// 表示装置の写像。`late` は、境に当たった画素をいつも後にするか。
///
/// # 契約
/// - 後: 転送元の画素の番号 (転送元の大きさより小さい) @kani(ddraw_scaled_pixels_stay_in_the_source) @test(sake::guests ddscale::the_default_host_matches_windows)
fn device_index(from: u32, to: u32, i: u32, late: bool) -> Option<u32> {
    let last = from.checked_sub(1)?;
    // 拡大の歩みは、端の画素から端の画素まで。
    let (rise, run) = if from < to { (last, to.checked_sub(1)?) } else { (from, to) };
    let middle = u64::from(i).checked_mul(2)?.checked_add(1)?.checked_mul(u64::from(rise))?;
    let whole = u64::from(run).checked_mul(2)?;
    let index = u32::try_from(middle.checked_div(whole)?).ok()?;
    // 割り切れない歩みは切り捨てた値で持たれるので、境に当たる画素は前になる。
    let early = !late && middle.checked_rem(whole)? == 0 && rise.checked_rem(run)? != 0;
    Some(if early { index.checked_sub(1)? } else { index }.min(last))
}

/// 転送元の矩形を鏡に映す向き。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mirror {
    /// 左右 (DDBLTFX_MIRRORLEFTRIGHT)。
    pub across: bool,
    /// 上下 (DDBLTFX_MIRRORUPDOWN)。
    pub down: bool,
}

/// 転送元の矩形を転送先の矩形へ [`scale_index`] の規則で写した画のうち、面に入る部分だけを書く。面の左上の画素は、転送先の座標の
/// `corner` にある。転送先の矩形は面よりどれだけ大きくても (画面の外へ出ても) よく、面の外の画素は計算しない。
///
/// # 契約
/// - 拒む: 変換も無いのに画素のバイト数が違う、転送元の矩形が面の外、転送先の矩形が空なら何も書かずに `None`。バイト列が面より短ければ、書けたところまで書いて `None` @test(a_part_of_a_transfer_matches_the_whole)
/// - 後: 面の各画素のうち転送先の矩形 (と [`Within::extra`] の画素) に入るものは、矩形の全体へ写したときと同じ画素。色のキーと同じ画素、クリップの矩形の外、転送先の矩形の外は変えない @test(a_part_of_a_transfer_matches_the_whole) @test(transfers_follow_the_pixel_model)
pub fn stretch(dst: &mut [u8], plane: Plane, corner: Point<i32>, source: Source<'_>, transfer: Transfer, clip: Option<&[Rect]>) -> Option<()> {
    let Transfer { from, to, key: _, mirror: _, within: _, means: _, tint } = transfer;
    if tint.is_none() && plane.format().bytes() != source.plane.format().bytes() || !source.plane.contains(from) {
        return None;
    }
    to.width()?;
    to.height()?;
    let bounds = plane.bounds().moved(corner)?;
    // 転送先の矩形が面の外でも、左の余分な画素は面に入りうる。
    let part = to.overlap(bounds).absent(Absent::NotFound, Rect { right: to.left, ..to });
    let work = Work { source, transfer, corner, part };
    match clip {
        None => {
            work.region(dst, plane, bounds)?;
            work.trail(dst, plane, bounds)?;
        }
        // クリップの矩形があるとき、どれかに入る画素だけを写す (実機: ddclip)。重なる矩形は同じ画素を同じ値で書き直すだけ。
        Some(rects) => {
            for rect in rects {
                work.region(dst, plane, *rect)?;
                work.trail(dst, plane, *rect)?;
            }
        }
    }
    Some(())
}

/// 座標 `from` から `to` までの隔たり。
///
/// # 契約
/// - 拒む: `to` が `from` より小さければ `None` @kani(ddraw_distances_cover_every_coordinate)
/// - 後: `to` - `from` (32 ビットの全ての座標の組で正しい) @kani(ddraw_distances_cover_every_coordinate)
pub(super) const fn distance(from: i32, to: i32) -> Option<u32> {
    if to < from { None } else { Some(to.abs_diff(from)) }
}

/// 矩形の中の 32 ビットの画素の上の 8 ビットを 0 にする。
///
/// # 契約
/// - 後: 矩形の中の画素の上の 8 ビットは 0。色と、矩形の外は変えない @test(high_bits_are_cleared_only_in_the_rectangle)
pub fn clear_high_bits(bytes: &mut [u8], plane: Plane, rect: Rect) -> Option<()> {
    if !plane.contains(rect) {
        return None;
    }
    let columns = u32::try_from(rect.left).ok()?..u32::try_from(rect.right).ok()?;
    let rows = u32::try_from(rect.top).ok()?..u32::try_from(rect.bottom).ok()?;
    if plane.format().is_flat() && plane.format().bytes() == 4 {
        // 画素を一つずつ番地から引くと画面の大きさの矩形で重いので、行ごとに上の 1 バイトだけを消す。
        let length = usize::try_from(plane.format().row(columns.end.checked_sub(columns.start)?)?).ok()?;
        for y in rows {
            let start = usize::try_from(plane.offset(Point { x: columns.start, y })?).ok()?;
            for [_, _, _, high] in bytes.get_mut(start..start.checked_add(length)?)?.as_chunks_mut::<4>().0 {
                *high = 0;
            }
        }
        return Some(());
    }
    for y in rows {
        for x in columns.clone() {
            let color = plane.get(bytes, Point { x, y })? & 0x00FF_FFFF;
            plane.put(bytes, Point { x, y }, color)?;
        }
    }
    Some(())
}
