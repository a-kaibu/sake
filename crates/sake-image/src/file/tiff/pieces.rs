//! 帯とタイルに分けた画素を、上からの行に並べる。

use sake_num::{Absent, OrAbsent as _};

use super::ifd::Page;
use super::packed::Compression;
use crate::Size;
use crate::file::Unread;

/// タイルの一辺の上限。
const TILE: u32 = 4096;

/// 帯とタイルの中身の書き方。
#[derive(Clone, Copy, Debug)]
pub(super) struct Coding {
    /// 圧縮。
    pub(super) compression: Compression,
    /// 左の画素との差で書いたときの、一つの画素のバイト数。
    pub(super) differenced: Option<usize>,
}

/// 画素の値の並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Arrangement {
    /// 画素ごとに全ての値。
    Together,
    /// 値の番目ごとの面。
    Apart,
}

/// 絵の画素の並び。
#[derive(Clone, Copy, Debug)]
pub(super) struct Shape {
    /// 大きさ。
    pub(super) size: Size,
    /// 一つの画素のビット数。
    pub(super) pixel: u32,
}

impl Shape {
    /// 幅 `width` の一行のバイト数。
    ///
    /// # 契約
    /// - 拒む: 数え切れなければ `Unmeasured` @test(unmeasured_tiffs_are_not_read)
    /// - 後: 端数を切り上げたバイト数 @test(tiles_are_placed_side_by_side)
    pub(super) fn row(self, width: u32) -> Result<usize, Unread> {
        width.checked_mul(self.pixel).and_then(|bits| usize::try_from(bits.div_ceil(8)).ok()).ok_or(Unread::Unmeasured)
    }
}

/// ファイルの中の帯かタイルの場所の並び。
#[derive(Clone, Copy)]
struct Places<'a> {
    /// 始まり。
    starts: &'a [u32],
    /// 長さ。
    counts: Option<&'a [u32]>,
}

impl Places<'_> {
    /// `index` 番目の中身を `need` バイトに解き、行の長さ `row` ごとに差を戻す。
    ///
    /// # 契約
    /// - 拒む: 場所が無いか中身が足りなければ `Unmeasured` @test(unmeasured_tiffs_are_not_read)
    /// - 後: ちょうど `need` バイト @test(tiles_are_placed_side_by_side)
    fn piece(self, data: &[u8], coding: Coding, index: usize, (need, row): (usize, usize)) -> Result<Vec<u8>, Unread> {
        let start = self.starts.get(index).and_then(|&start| usize::try_from(start).ok());
        let from = start.and_then(|start| data.get(start..)).ok_or(Unread::Unmeasured)?;
        // 圧縮しない中身の長さの札は使わない。
        let piece = if coding.compression == Compression::Stored {
            from
        } else {
            let length = self.counts.and_then(|counts| counts.get(index)).and_then(|&count| usize::try_from(count).ok());
            length.and_then(|length| from.get(..length)).ok_or(Unread::Unmeasured)?
        };
        let mut piece = coding.compression.unpacked(piece, need)?;
        if let Some(step) = coding.differenced {
            piece.chunks_mut(row.max(1)).for_each(|line| summed(line, step));
        }
        Ok(piece)
    }
}

/// ページの画素の、上からの行。画素ごとに並ぶ画素は、タイルがあればタイル、無ければ帯。
///
/// # 契約
/// - 拒む: 読めない帯やタイルと、面を分けたタイルは `Unmeasured` @test(unmeasured_tiffs_are_not_read)
/// - 後: 絵の高さの数の行 @test(tiff_pages_are_decoded) @test(tiles_are_placed_side_by_side) @test(planes_are_woven_into_pixels)
pub(super) fn lines(data: &[u8], page: &Page, shape: Shape, coding: Coding, arrangement: Arrangement) -> Result<Vec<Vec<u8>>, Unread> {
    let tiled = page.numbers(322)?.is_some();
    match arrangement {
        Arrangement::Together if tiled => tiles(data, page, shape, coding),
        Arrangement::Together => {
            let places = Places { starts: page.numbers(273)?.ok_or(Unread::Unmeasured)?, counts: page.numbers(279)? };
            strips(data, page, shape, coding, places)
        }
        // 面を分けたタイルは測っていない。
        Arrangement::Apart if tiled => Err(Unread::Unmeasured),
        Arrangement::Apart => planes(data, page, shape, coding),
    }
}

/// 面を分けた帯の画素の行。面は値の順に、それぞれ同じ数の帯で並ぶ。
///
/// # 契約
/// - 拒む: 帯の数が面の数の倍でないか中身が足りなければ `Unmeasured` @test(unmeasured_tiffs_are_not_read)
/// - 後: 画素ごとに値を並べ直した行 @test(planes_are_woven_into_pixels)
fn planes(data: &[u8], page: &Page, shape: Shape, coding: Coding) -> Result<Vec<Vec<u8>>, Unread> {
    let count = usize::try_from(page.single(277, Some(1))?).map_err(|_| Unread::Unmeasured)?;
    let starts = page.numbers(273)?.ok_or(Unread::Unmeasured)?;
    let counts = page.numbers(279)?;
    let samples = u32::try_from(count).map_err(|_| Unread::Unmeasured)?;
    let one = Shape { size: shape.size, pixel: shape.pixel.checked_div(samples).ok_or(Unread::Unmeasured)? };
    let width = usize::try_from(one.pixel / 8).map_err(|_| Unread::Unmeasured)?;
    let each = starts.len().checked_div(count).filter(|&each| each > 0 && each.checked_mul(count) == Some(starts.len())).ok_or(Unread::Unmeasured)?;
    let mut planes = Vec::new();
    for plane in 0..count {
        let from = plane.saturating_mul(each);
        let part = |all: &[u32]| all.get(from..from.saturating_add(each)).map(<[u32]>::to_vec);
        let starts = part(starts).ok_or(Unread::Unmeasured)?;
        let counts = match counts {
            Some(counts) => Some(part(counts).ok_or(Unread::Unmeasured)?),
            None => None,
        };
        planes.push(strips(data, page, one, coding, Places { starts: &starts, counts: counts.as_deref() })?);
    }
    let height = planes.first().map(Vec::len).ok_or(Unread::Unmeasured)?;
    let mut lines = Vec::new();
    for y in 0..height {
        let mut line = Vec::new();
        for x in 0..usize::try_from(shape.size.width).map_err(|_| Unread::Unmeasured)? {
            let from = x.saturating_mul(width);
            for plane in &planes {
                let value = plane.get(y).and_then(|row| row.get(from..from.saturating_add(width))).ok_or(Unread::Unmeasured)?;
                line.extend_from_slice(value);
            }
        }
        lines.push(line);
    }
    Ok(lines)
}

/// タイルに分けた画素の行。
///
/// # 契約
/// - 拒む: 数の合わないタイル、16 の倍数でないか大きすぎるタイルは `Unmeasured` @test(unmeasured_tiffs_are_not_read)
/// - 後: 絵の高さの数の行 @test(tiles_are_placed_side_by_side)
fn tiles(data: &[u8], page: &Page, shape: Shape, coding: Coding) -> Result<Vec<Vec<u8>>, Unread> {
    let tile = Size { width: page.single(322, None)?, height: page.single(323, None)? };
    let sides = [tile.width, tile.height];
    if sides.iter().any(|&side| side == 0 || side % 16 != 0 || side > TILE) {
        return Err(Unread::Unmeasured);
    }
    let places = Places { starts: page.numbers(324)?.ok_or(Unread::Unmeasured)?, counts: page.numbers(325)? };
    let across = shape.size.width.div_ceil(tile.width);
    let down = shape.size.height.div_ceil(tile.height);
    if usize::try_from(u64::from(across).saturating_mul(u64::from(down))).ok() != Some(places.starts.len()) {
        return Err(Unread::Unmeasured);
    }
    let (row, step) = (shape.row(shape.size.width)?, shape.row(tile.width)?);
    let height = usize::try_from(tile.height).map_err(|_| Unread::Unmeasured)?;
    let need = step.checked_mul(height).ok_or(Unread::Unmeasured)?;
    let across = usize::try_from(across).map_err(|_| Unread::Unmeasured)?;
    let mut lines = Vec::new();
    let mut left = shape.size.height;
    for band in 0..usize::try_from(down).map_err(|_| Unread::Unmeasured)? {
        let tiles = (0..across).map(|at| places.piece(data, coding, band.saturating_mul(across).saturating_add(at), (need, step))).collect::<Result<Vec<_>, _>>()?;
        let kept = left.min(tile.height);
        left = left.saturating_sub(kept);
        for y in 0..usize::try_from(kept).map_err(|_| Unread::Unmeasured)? {
            let from = y.saturating_mul(step);
            let mut line: Vec<u8> = tiles.iter().flat_map(|tile| tile.get(from..from.saturating_add(step)).absent(Absent::PastEnd, &[])).copied().collect();
            line.truncate(row);
            lines.push(line);
        }
    }
    Ok(lines)
}

/// 帯に分けた画素の行。
///
/// # 契約
/// - 拒む: 帯の数が合わないか中身が足りなければ `Unmeasured` @test(unmeasured_tiffs_are_not_read)
/// - 後: 絵の高さの数の行 @test(tiff_pages_are_decoded)
fn strips(data: &[u8], page: &Page, shape: Shape, coding: Coding, places: Places<'_>) -> Result<Vec<Vec<u8>>, Unread> {
    let row = shape.row(shape.size.width)?;
    let height = shape.size.height;
    let each = page.single(278, Some(height))?.min(height);
    if each == 0 || usize::try_from(height.div_ceil(each)).ok() != Some(places.starts.len()) {
        return Err(Unread::Unmeasured);
    }
    let mut lines = Vec::new();
    let mut left = height;
    for index in 0..places.starts.len() {
        let held = left.min(each);
        left = left.saturating_sub(held);
        let need = usize::try_from(held).ok().and_then(|held| held.checked_mul(row)).ok_or(Unread::Unmeasured)?;
        lines.extend(places.piece(data, coding, index, (need, row))?.chunks(row.max(1)).map(<[u8]>::to_vec));
    }
    Ok(lines)
}

/// 左の画素との差で書いた行を戻す。`step` は一つの画素のバイト数。
///
/// # 契約
/// - 後: 左から順に足した値 @test(tiff_pages_are_decoded)
fn summed(row: &mut [u8], step: usize) {
    for at in step..row.len() {
        let left = at.checked_sub(step).and_then(|left| row.get(left)).copied().absent(Absent::PastEnd, 0);
        if let Some(byte) = row.get_mut(at) {
            *byte = byte.wrapping_add(left);
        }
    }
}
