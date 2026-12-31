//! ブラシで面を塗る。

#[cfg(test)]
mod tests;

use core::convert::identity;

use sake_num::host_len;
use sake_raster::geom::Point;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::{BLACK, Inside, Pattern, WHITE, broken, pattern};
use crate::canvas::{Canvas, Pixels, Target, band_of, read, write};
use crate::dc::Hgdi;
use crate::ink::{Inked, rop2};
use crate::paint::{runs, words};
use crate::state::{Bitmap, Format};
use crate::surface::{Area, Operands, Region, Rgb, rop3, uses_pattern};
use crate::tile::Reading;
use crate::tools::Brush;

/// PATCOPY の番号。
const PATCOPY: u8 = 0xF0;
/// WHITENESS の番号。
const WHITENESS: u8 = 0xFF;
/// BLACKNESS の番号。
const BLACKNESS: u8 = 0x00;

/// clip の中の領域 `clipped` を、選んだブラシ `brush` と ROP の番号 `code` で塗る。
///
/// # Errors
///
/// 測っていない色と面、読み書きできない帯。
pub fn fill(canvas: &mut dyn Canvas, guest: &mut Guest<'_>, target: &Target, clipped: &Region, brush: Brush, code: u8) -> Result<(), Halt> {
    if clipped.is_empty() {
        return Ok(());
    }
    if let (WHITENESS | BLACKNESS, Pixels::Device { bitmap, format: Format::Screen, .. }) = (code, &target.pixels) {
        // 転送元も転送先も模様も使わず、画素の 32 ビットの全てが 1 か 0 になる。
        let (color, top) = if code == WHITENESS { (WHITE, 0xFF) } else { (BLACK, 0) };
        for part in clipped.areas() {
            fill_device(canvas, &target.pixels, *bitmap, *part, color, top)?;
        }
        return Ok(());
    }
    let pat = if uses_pattern(code) { pattern(canvas, brush, target)? } else { Some(Pattern::Solid(0)) };
    let Some(pat) = pat else { return Ok(()) };
    if let (PATCOPY, Pattern::Solid(raw), Pixels::Device { bitmap, format: Format::Screen, .. }) = (code, &pat, &target.pixels) {
        // PATCOPY は転送先を参照しない。
        let [blue, green, red, top] = raw.to_le_bytes();
        let color = Rgb { red, green, blue };
        for part in clipped.areas() {
            fill_device(canvas, &target.pixels, *bitmap, *part, color, top)?;
        }
        return Ok(());
    }
    for part in clipped.areas() {
        let pat = pat.laid(*part, Reading::of_rop3(code))?;
        paint(canvas, guest, &target.pixels, *part, |x, y, old| Ok(rop3(code, Operands { pattern: pat.at(Point { x, y }), source: 0, destination: old })), identity)?;
    }
    Ok(())
}

/// 図形の中をブラシで塗る。ブラシは PatBlt ではなく DC の ROP2 で混ぜる (kikizake lines の random 系列で実機から測った規則)。
///
/// # Errors
///
/// 測っていない色と面、読み書きできない帯。
pub fn fill_shape(canvas: &mut dyn Canvas, guest: &mut Guest<'_>, target: &Target, area: Area, brush: Brush) -> Result<(), Halt> {
    fill_region(canvas, guest, target, &target.clip.intersect(area), brush)
}

/// clip の中の領域 `clipped` を、選んだブラシと DC の ROP2 で塗る。
///
/// # Errors
///
/// 測っていない色と面、読み書きできない帯。
pub(crate) fn fill_region(canvas: &mut dyn Canvas, guest: &mut Guest<'_>, target: &Target, clipped: &Region, brush: Brush) -> Result<(), Halt> {
    if clipped.is_empty() {
        return Ok(());
    }
    let Some(pat) = Inside::of(canvas, brush, target)? else { return Ok(()) };
    let mode = target.dc.attributes.rop2();
    for part in clipped.areas() {
        let pat = pat.laid(*part, Reading::of_rop2(mode))?;
        paint(canvas, guest, &target.pixels, *part, |x, y, old| {
            let Some(pen) = pat.value(Point { x, y }) else { return Ok(old) };
            Ok(rop2(mode, Inked { pen, below: old }))
        }, identity)?;
    }
    Ok(())
}

/// 面の中の空でない矩形 `area` の各画素を `pixel(x, y, 転送先)` の値にする。
///
/// 帯の読み書きと面の外の画素の失敗は `stop` で呼び手の誤りにする。
///
/// # Errors
///
/// `pixel` の誤りと、読み書きできない帯。
pub fn paint<E>(
    canvas: &mut dyn Canvas, guest: &mut Guest<'_>, pixels: &Pixels, area: Area, mut pixel: impl FnMut(u32, u32, u32) -> Result<u32, E>, stop: impl Fn(Halt) -> E,
) -> Result<(), E> {
    let band = match band_of(pixels, area) {
        Ok(band) => band,
        Err(halt) => return Err(stop(halt)),
    };
    let mut bytes = match read(canvas, guest, pixels, band) {
        Ok(bytes) => bytes,
        Err(halt) => return Err(stop(halt)),
    };
    let coord = |value: i64| u32::try_from(value).map_err(|_| stop(broken("面の外の画素")));
    let (left, right) = (coord(area.left)?, coord(area.right)?);
    let mut row = Vec::new();
    for y in coord(area.top)?..coord(area.bottom)? {
        band.read_row(&bytes, y, left..right, &mut row).ok_or(stop(broken("帯の外の画素")))?;
        for (x, value) in (left..right).zip(row.iter_mut()) {
            *value = pixel(x, y, *value)?;
        }
        band.write_row(&mut bytes, Point { x: left, y }, &row).ok_or(stop(broken("帯の外の画素")))?;
    }
    match write(canvas, guest, pixels, band, &bytes) {
        Ok(()) => Ok(()),
        Err(halt) => Err(stop(halt)),
    }
}

/// ホストが持つカラー装置ビットマップの矩形を一色にする。`top` は塗った後の上の 8 ビット。
fn fill_device(canvas: &mut dyn Canvas, pixels: &Pixels, bitmap: Hgdi, area: Area, color: Rgb, top: u8) -> Result<(), Halt> {
    // 従来の読み書きと同じ帯を先に検査する。一行だけの帯は既に必要な列に切られている。
    let band = band_of(pixels, area)?.range().ok_or(broken("帯の長さ"))?;
    let cells = words(band);
    let (rows, columns) = runs(cells.clone(), host_len(pixels.layout().width()), area).ok_or(broken("帯の外の画素"))?;
    if !matches!(canvas.bitmap(bitmap), Some(Bitmap::Device(device)) if device.pixels.get(cells.clone()).is_some()) {
        return Err(broken("装置のビットマップか、その中の帯が無い"));
    }
    let Some(device) = canvas.device_mut(bitmap) else { return Ok(()) };
    for row in rows {
        let run = row.saturating_add(columns.start)..row.saturating_add(columns.end);
        if let Some(slots) = device.pixels.get_mut(run.clone()) {
            slots.fill(color);
        }
        device.paint_spare(run, top);
    }
    Ok(())
}
