//! 行ごとの画素 ([`Rows`]) を面へ書く。

use sake_geom::Point;
use sake_num::Clamped as _;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::{Mix, Source, broken};
use crate::canvas::{Canvas, Pixels, Target, band_of, read, write};
use crate::dc::Hgdi;
use crate::rows::{Rows, Strip, overlay};
use crate::state::{Bitmap, Format};
use crate::surface::{Area, Depth};
use crate::transfer::{Grid, cells, fills_band, height_of, width_of};
use crate::windowed::Pane;

/// `usize` にした座標。
fn index(value: i64) -> Result<usize, Halt> {
    usize::try_from(value).map_err(|_| broken("面の外の画素"))
}

/// 32 ビットの DIB 同士の SRCCOPY で、読み書きする帯を丸ごと使うときはバイトのまま写す。
/// 面が重なっても、いつもの転送と同じく書く前に全部読む。切り抜きが複数あるときは
/// 一つ目を書いてから二つ目を読めないので、通常の道に任せる。
pub(super) fn copy_dib(canvas: &mut dyn Canvas, guest: &mut Guest<'_>, target: &Target, within: Area, source: Source<'_>) -> Result<Option<u64>, Halt> {
    let (Pixels::Guest(src), Pixels::Guest(dst), [clip]) = (source.pixels, &target.pixels, target.clip.areas()) else { return Ok(None) };
    if source.mix != Mix::Same || src.layout.depth() != Depth::Rgb32 || dst.layout.depth() != Depth::Rgb32 {
        return Ok(None);
    }
    let part = clip.intersect(within);
    let (dx, dy) = source.shift;
    let from = part.shift(Point { x: dx, y: dy });
    // 借りた面の stride は指定値。バイト数が一致しても、列の一部だけを写す場合は帯の先頭からは読めない。
    if part.is_empty() || part.left != 0 || part.right != i64::from(dst.layout.width()) || from.left != 0 || from.right != i64::from(src.layout.width()) {
        return Ok(None);
    }
    let (Ok(input), Ok(output)) = (band_of(source.pixels, from), band_of(&target.pixels, part)) else { return Ok(None) };
    let count = cells(part);
    if !fills_band(input.len, count) || !fills_band(output.len, count) {
        return Ok(None);
    }
    let mut bytes = read(canvas, guest, source.pixels, input)?;
    if src.layout.top_down() != dst.layout.top_down() && height_of(part) > 1 {
        let mut lines = bytes.chunks_exact_mut(sake_num::host_len(src.layout.stride()).max(1));
        while let (Some(first), Some(last)) = (lines.next(), lines.next_back()) {
            first.swap_with_slice(last);
        }
    }
    write(canvas, guest, &target.pixels, output, &bytes)?;
    Ok(Some(count))
}

/// カラー装置ビットマップの矩形を `rows` の画素にし、その画素の上の 8 ビットも値の上の 8 ビットにする。
///
/// 矩形・行・面の大きさは書く前に全て確かめる。
///
/// # Errors
///
/// 矩形が面の外、行が足りない、ビットマップが無い。
pub fn replace_color_device(canvas: &mut dyn Canvas, pixels: &Pixels, bitmap: Hgdi, area: Area, rows: &Rows<'_>) -> Result<(), Halt> {
    let (left, right) = (index(area.left)?, index(area.right)?);
    let width = usize::try_from(pixels.layout().width()).map_err(|_| broken("面の幅"))?;
    if left >= right || right > width {
        return Err(broken("面の外の画素"));
    }
    let columns = left..right;
    let (top, bottom) = (index(area.top)?, index(area.bottom)?);
    band_of(pixels, area)?;
    if (top..bottom).enumerate().any(|(at, _)| rows.row(at).is_none_or(|row| row.len() != columns.len())) {
        return Err(broken("転送元の画素の数"));
    }
    if !matches!(canvas.bitmap(bitmap), Some(Bitmap::Device(device)) if bottom.checked_mul(width).is_some_and(|end| end <= device.pixels.len())) {
        return Err(broken("装置のビットマップか、その中の帯が無い"));
    }
    let Some(device) = canvas.device_mut(bitmap) else { return Ok(()) };
    for (at, y) in (top..bottom).enumerate() {
        let run = Grid(width).cells(y, columns.clone());
        let row = rows.row(at).ok_or(broken("転送元の画素の数"))?;
        device.write_raws(run.start, row).ok_or(broken("32 ビットの装置のビットマップの外の行"))?;
    }
    Ok(())
}

/// 転送先の面の中の空でない矩形 `area` を、`rows` の画素で置き換え、置き換えた画素の数を返す。
///
/// [`crate::brushing::paint`] で転送先の値を使わずに同じ値を書いたのと同じ。
///
/// # Errors
///
/// 行か列の足りない `rows`、面の外の矩形、書けない面。
pub fn replace(canvas: &mut dyn Canvas, guest: &mut Guest<'_>, pixels: &Pixels, area: Area, rows: &Rows<'_>) -> Result<u64, Halt> {
    let band = band_of(pixels, area)?;
    let coord = |value: i64| u32::try_from(value).map_err(|_| broken("面の外の画素"));
    let (left, right, top, bottom) = (coord(area.left)?, coord(area.right)?, coord(area.top)?, coord(area.bottom)?);
    let painted = cells(area);
    let columns = usize::try_from(u32::clamped(width_of(area))).map_err(|_| broken("面の幅"))?;
    let height = usize::try_from(u32::clamped(height_of(area))).map_err(|_| broken("面の高さ"))?;
    let row = |at: usize| rows.row(at).filter(|row| row.len() == columns).ok_or(broken("転送元の画素の数"));
    if let Pixels::Window { pane: Pane::Client(hwnd), layout } = pixels && layout.depth() == Depth::Rgb32 && layout.top_down() {
        if right > layout.width() {
            return Err(broken("面の外の画素"));
        }
        for at in 0..height {
            row(at)?;
        }
        let (top, left) = (index(i64::from(top))?, index(i64::from(left))?);
        canvas.surfaces_mut().cover(*hwnd, |y, from, line| {
            if let Some(row) = y.checked_sub(top).and_then(|at| rows.row(at)) {
                overlay(line.as_chunks_mut::<4>().0, from, Strip { from: left, row });
            }
        }).ok_or(broken("DC のウィンドウが無い"))?;
        return Ok(painted);
    }
    if let Pixels::Device { bitmap, format: Format::Screen, .. } = pixels {
        replace_color_device(canvas, pixels, *bitmap, area, rows)?;
        return Ok(painted);
    }
    // 帯の全てのバイトを書くなら、前の内容は読まない。
    let whole = pixels.layout().depth() == Depth::Rgb32 && fills_band(band.len, painted);
    let mut bytes = if whole { vec![0; band.range().ok_or(broken("帯の長さ"))?.len()] } else { read(canvas, guest, pixels, band)? };
    for (at, y) in (top..bottom).enumerate() {
        band.write_row(&mut bytes, Point { x: left, y }, row(at)?).ok_or(broken("帯の外の画素"))?;
    }
    write(canvas, guest, pixels, band, &bytes)?;
    Ok(painted)
}
