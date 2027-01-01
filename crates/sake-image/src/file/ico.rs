//! ICO と CUR。
//!
//! 見出しの後の目録が絵を一つずつ指す。絵は PNG か、高さを 2 倍に書いた BITMAPINFOHEADER の後にパレット・画素・透明の印が
//! 並ぶもの。絵はどれも Bgra32 で 96 DPI。Windows が返す絵の順は [`order`]。測った規則は docs/measured/windowscodecs.md。

mod dib;
mod order;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};

use super::{Fault, Picture, Reads, Unread, dword, png, word};
use crate::Format;
use order::{Shape, Source, order};

/// 目録の一つの長さ。
const ENTRY: usize = 16;

/// ICO か CUR の名乗りで始まるか。
///
/// # 契約
/// - 後: 予約の 0 と、種類の 1 (ICO) か 2 (CUR) で始まれば真 @test(only_icons_and_cursors_are_read_as_icons)
pub(super) fn named(data: &[u8]) -> bool {
    data.starts_with(&[0, 0, 1, 0]) || data.starts_with(&[0, 0, 2, 0])
}

/// 目録の一つが指す絵。
enum Read {
    /// 絵。
    Frame(Picture, Shape),
    /// 数に入れない (絵として読めない物)。
    Dropped,
}

/// ICO を読み、絵を Windows の順に並べる。
///
/// # 契約
/// - 拒む: 絵が 0 なら `Header`、目録がファイルに収まらないか読める絵が無ければ `Pixels`、測っていない作りと順の決まらない組は `Unmeasured` @test(broken_icons_answer_as_windows)
/// - 後: 読める絵だけの並び @test(icons_are_decoded_to_bgra)
pub(super) fn read(data: &[u8]) -> Result<Vec<Picture>, Unread> {
    let count = usize::from(word(data, 4).ok_or(Unread::Unmeasured)?);
    if count == 0 {
        return Err(Fault::Header.into());
    }
    let directory = data.get(6..).and_then(|rest| rest.get(..count.checked_mul(ENTRY)?)).ok_or(Fault::Pixels)?;
    let mut frames = Vec::new();
    for entry in directory.as_chunks::<ENTRY>().0 {
        match picture(data, entry, count == 1)? {
            Read::Frame(picture, shape) => frames.push((picture, shape)),
            Read::Dropped => {}
        }
    }
    if frames.is_empty() {
        return Err(Fault::Pixels.into());
    }
    let shapes: Vec<Shape> = frames.iter().map(|&(_, shape)| shape).collect();
    let places = order(&shapes)?;
    let mut frames: Vec<Option<(Picture, Shape)>> = frames.into_iter().map(Some).collect();
    let ordered: Option<Vec<_>> = places.into_iter().map(|at| frames.get_mut(at).and_then(Option::take)).collect();
    crowded(ordered.ok_or(Unread::Unmeasured)?)
}

/// 順に並んだ絵。一つ目より小さい PNG の絵は、Windows が画素を写せない (WINCODEC_ERR_INSUFFICIENTBUFFER)。
///
/// # 契約
/// - 拒む: 一つ目より片方の辺だけが小さい PNG の絵は `Unmeasured` @test(smaller_png_frames_cannot_be_copied)
/// - 後: 幅も高さも一つ目より小さい PNG の絵だけが画素を持たない @test(smaller_png_frames_cannot_be_copied)
fn crowded(frames: Vec<(Picture, Shape)>) -> Result<Vec<Picture>, Unread> {
    let Some(first) = frames.first().map(|&(_, shape)| shape.size) else { return Err(Unread::Unmeasured) };
    let settled = |(picture, shape): (Picture, Shape)| {
        let size = shape.size;
        let smaller = (size.width < first.width, size.height < first.height);
        match (shape.source, smaller) {
            (Source::Png, (true, true)) => Ok(Picture { pixels: Err(Fault::Buffer), ..picture }),
            (Source::Png, (true, false) | (false, true)) => Err(Unread::Unmeasured),
            (Source::Png, (false, false)) | (Source::Dib(_), _) => Ok(picture),
        }
    };
    frames.into_iter().map(settled).collect()
}

/// 目録の一つ `entry` の指す絵。`alone` は目録が一つだけか。
///
/// # 契約
/// - 拒む: 圧縮した絵は `Pixels`、測っていない作りは `Unmeasured` @test(broken_icons_answer_as_windows)
/// - 後: 読めた絵か、数に入れない印 @test(broken_icons_answer_as_windows)
fn picture(data: &[u8], entry: &[u8], alone: bool) -> Result<Read, Unread> {
    let (Some(length), Some(start)) = (dword(entry, 8), dword(entry, 12)) else { return Err(Unread::Unmeasured) };
    let range = usize::try_from(start).ok().zip(usize::try_from(length).ok());
    let Some(body) = range.and_then(|(start, length)| data.get(start..)?.get(..length)) else { return Ok(Read::Dropped) };
    if body.starts_with(png::SIGNATURE) {
        return png_picture(body);
    }
    let side = |at: usize| match entry.get(at) {
        Some(&0) => Some(256),
        Some(&side) => Some(u32::from(side)),
        None => None,
    };
    let (Some(width), Some(height)) = (side(0), side(1)) else { return Err(Unread::Unmeasured) };
    dib::read(body, crate::Size { width, height }, alone)
}

/// PNG の絵。透明度のある 8 ビットの絵だけを数える。
///
/// # 契約
/// - 拒む: 測っていない色の種類と深さ、壊れた中身は `Unmeasured` @test(broken_icons_answer_as_windows)
/// - 後: 解像度の塊によらず 96 DPI の Bgra32 @test(icons_are_decoded_to_bgra)
fn png_picture(body: &[u8]) -> Result<Read, Unread> {
    let depth = body.get(24).copied().absent(Absent::PastEnd, 0);
    let kind = body.get(25).copied().absent(Absent::PastEnd, 0);
    match (depth, kind) {
        (8, 4 | 6) => {}
        (8, 0 | 2 | 3) | (16, 4 | 6) | (0, _) => return Ok(Read::Dropped),
        _ => return Err(Unread::Unmeasured),
    }
    let Ok((picture, _)) = png::read(body) else { return Err(Unread::Unmeasured) };
    if picture.format != Format::Bgra32 || picture.pixels.is_err() {
        return Err(Unread::Unmeasured);
    }
    let shape = Shape { size: picture.size, source: Source::Png };
    Ok(Read::Frame(Picture { resolution: [96.0; 2], palette: None, reads: Reads::Once, ..picture }, shape))
}
