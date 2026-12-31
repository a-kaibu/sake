//! 画素を読み書きする関数: `SetPixel`・`SetPixelV`・`GetPixel`。
//!
//! 装置のビットマップはホストの画素の列を、他の面はゲストのメモリの帯を読み書きする (guest/gdi.golden・
//! guest/devbitmap.golden・guest/bmpmake.golden)。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_geom::Size;
use sake_raster::color::Rgb;
use sake_raster::gdi::map::Bits;
use sake_raster::geom::Point;
use sake_winapi::args::{Color, Coord, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use crate::brushing::{ink, paint};
use crate::canvas::{Pixels, Target, band_of, clipped, read, target, undrawable};
use crate::cases::Gdi32Case;
use crate::clipping::{Table, drawn};
use crate::colorref::ColorRef;
use crate::dc::Hgdi;
use crate::measures::displaced;
use crate::mono::{BLACK, WHITE};
use crate::paint::pixel_index;
use crate::family::stock;
use crate::state::{Bitmap, DcState, Format};
use crate::surface::{Area, from_raw, to_raw};
use crate::windowed::Pane;

/// 標準のパレットの GetStockObject の番号 (DEFAULT_PALETTE)。
pub(crate) const DEFAULT_PALETTE: u32 = 15;
/// CLR_INVALID。
const CLR_INVALID: u32 = 0xFFFF_FFFF;
/// COLORREF の上位のバイト。
const COLORREF: u8 = 0;
/// PALETTEINDEX の上位のバイト。
const PALETTEINDEX: u8 = 1;
/// PALETTERGB の上位のバイト。
const PALETTERGB: u8 = 2;
/// 白黒のビットマップで白になる灰色の明るさの下限 (guest/devbitmap.golden の mono.gray と mono.dark)。
const MONO_WHITE: u8 = 0x80;

/// 処理の関数が引数のほかに借りるもの。
pub struct Pixelwise<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Table,
    /// 面の画素を持つゲストのメモリ。
    pub guest: Guest<'a>,
    /// 動いているプログラムの幅の `LPtoDP` の丸め。
    pub bits: Bits,
}

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 内部の不変条件の違反。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// `SetPixel` の色 `value` を、形式 `format` の装置のビットマップの画素の色にする。`stock` は標準のパレットの項目。
///
/// 32 ビットは COLORREF と PALETTERGB の赤・緑・青そのまま、PALETTEINDEX は標準のパレットのその項目の色。白黒は灰色の
/// 明るさが 0x80 以上なら白、他は黒。
fn rounded(stock: &[u32], format: Format, value: u32) -> Result<Rgb, Halt> {
    let [red, green, blue, kind] = value.to_le_bytes();
    match (format, kind) {
        (Format::Screen, COLORREF | PALETTERGB) => Ok(Rgb { red, green, blue }),
        (Format::Screen, PALETTEINDEX) => {
            if blue != 0 {
                return Err(refused(Gdi32Case::PaletteIndexHighWord));
            }
            let entry = stock.get(usize::from(u16::from_le_bytes([red, green]))).ok_or_else(|| refused(Gdi32Case::PaletteIndexBeyondStock))?;
            let [red, green, blue, _] = entry.to_le_bytes();
            Ok(Rgb { red, green, blue })
        }
        (Format::Mono, COLORREF) => {
            if red != green || green != blue {
                return Err(refused(Gdi32Case::NonGrayColorToMono));
            }
            Ok(if red >= MONO_WHITE { WHITE } else { BLACK })
        }
        (Format::Screen | Format::Mono, _) => Err(refused(Gdi32Case::OtherColorForm)),
    }
}

/// 装置のビットマップの画素。`index` は面か clip の外なら `None`。
struct Held {
    bitmap: Hgdi,
    format: Format,
    index: Option<usize>,
}

/// DC が装置のビットマップを選んでいれば、論理の点の画素の位置。DC でないか描けない設定の DC なら `None` (面の描画の側が拒む)。
fn held(table: &dyn Table, dc: Hdc, x: Coord, y: Coord) -> Result<Option<Held>, Halt> {
    let Some(state) = table.dc(Hgdi(dc.0)).filter(|state| undrawable(state, table.standard_space()).is_none()) else { return Ok(None) };
    let Some(bitmap) = state.bitmap() else { return Ok(None) };
    let Some(Bitmap::Device(device)) = table.bitmap(bitmap) else { return Ok(None) };
    let bounds = Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(device.width), height: i64::from(device.height) });
    let by = state.place().map().shift().ok_or_else(|| refused(Gdi32Case::MappedDrawing))?;
    let at = displaced(Point { x: x.0, y: y.0 }, by);
    let inside = clipped(table.surfaces(), state, bounds).contains(at);
    let index = if inside { pixel_index(at, device.width) } else { None };
    Ok(Some(Held { bitmap, format: device.format, index }))
}

/// 論理の点の装置の点: 平行移動だけならそのずれ、伸縮と裏返しは `LPtoDP` と同じ丸め。世界の変換と回転・傾けは扱わない。
pub(crate) fn placed(state: &DcState, Point { x, y }: Point<i32>, bits: Bits) -> Result<Point<i64>, Halt> {
    let map = state.place().map();
    if let Some(by) = map.shift() {
        return Ok(displaced(Point { x, y }, by));
    }
    if !map.upright() || map.worldly() {
        return Err(refused(Gdi32Case::MappedDrawing));
    }
    let mut settled = *map;
    settled.settle();
    let Point { x, y } = settled.to_device(Point { x, y }, bits);
    Ok(Point { x: i64::from(x), y: i64::from(y) })
}

/// 面の 1 画素。`at` は面と clip の外なら `None`。
struct Spot {
    target: Target,
    at: Option<Area>,
}

/// DC が描く先の、論理の点の画素。
fn spot(table: &dyn Table, dc: Hdc, at: Point<i32>, bits: Bits) -> Result<Spot, Halt> {
    let state = table.dc(Hgdi(dc.0)).ok_or_else(|| refused(Gdi32Case::NotDc))?;
    if let Some(case) = undrawable(state, table.standard_space()) {
        return Err(refused(case));
    }
    let target = target(table, state).map_err(drawn)?;
    let point = placed(&target.dc, at, bits)?;
    let at = target.clip.contains(point).then_some(Area::at(point, Size { width: 1, height: 1 }));
    Ok(Spot { target, at })
}

/// 論理の点の画素を色 `value` にし、書いた色の COLORREF を返す。面か clip の外なら `CLR_INVALID`。
fn put(lent: &mut Pixelwise<'_>, (dc, x, y, value): (Hdc, Coord, Coord, Color)) -> Result<u32, Halt> {
    if let Some(Held { bitmap, format, index }) = held(lent.table, dc, x, y)? {
        let Some(index) = index else { return Ok(CLR_INVALID) };
        let stock = lent.table.palette(stock(DEFAULT_PALETTE)).ok_or_else(|| broken("標準のパレットが無い"))?;
        let written = rounded(stock, format, value.0)?;
        let device = lent.table.device_mut(bitmap).ok_or_else(|| broken("装置のビットマップが無い"))?;
        let pixel = device.pixels.get_mut(index).ok_or_else(|| broken("装置のビットマップの外の画素"))?;
        *pixel = written;
        device.paint_spare(index..index.saturating_add(1), 0);
        return Ok(written.colorref());
    }
    let Spot { target, at } = spot(lent.table, dc, Point { x: x.0, y: y.0 }, lent.bits)?;
    let wanted = ink(lent.table, &target, ColorRef::new(value.0))?;
    let Some(at) = at else { return Ok(CLR_INVALID) };
    let (depth, palette) = (target.pixels.layout().depth(), target.pixels.palette());
    // SetPixel は 1 bpp でも最近色。ペン描画の完全一致とは異なる (gdi.golden の dib1.setpixel.near)。
    let raw = to_raw(wanted, depth, palette).ok_or_else(|| refused(Gdi32Case::DibEmptyColorTable))?;
    paint(lent.table, &mut lent.guest, &target.pixels, at, |_, _, _| Ok(raw), drawn)?;
    // 返すのは書いた画素の色 (形式で表せる色へ丸めた後)。
    let written = from_raw(raw, depth, palette).ok_or_else(|| broken("書いた画素の色"))?;
    Ok(written.colorref())
}

/// `SetPixel`: 画素を色にして、書いた画素の色の COLORREF を返す。面か clip の外なら `CLR_INVALID`。
///
/// # Errors
///
/// DC でないハンドル、描けない DC、伸縮と回転のある DC への装置のビットマップの画素、扱わない色の形式。
pub fn set_pixel(mut lent: Pixelwise<'_>, args: (Hdc, Coord, Coord, Color)) -> Result<Answer, Halt> {
    Ok(Answer::new(put(&mut lent, args)?))
}

/// `SetPixelV`: [`set_pixel`] と同じに書く。NULL の DC は `ERROR_INVALID_HANDLE` で FALSE、面か clip の外なら最後のエラーを
/// 変えずに FALSE、他は TRUE。
///
/// # Errors
///
/// [`set_pixel`] の拒むもの。
pub fn set_pixel_v(mut lent: Pixelwise<'_>, args: (Hdc, Coord, Coord, Color)) -> Result<Answer, Halt> {
    if args.0.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    Ok(Answer::new(u32::from(put(&mut lent, args)? != CLR_INVALID)))
}

/// `GetPixel`: 画素の色の COLORREF。面か clip の外なら `CLR_INVALID`。
///
/// # Errors
///
/// DC でないハンドル、描けない DC、ウィンドウの全体の DC、色表の外の番号の画素。
pub fn get_pixel(mut lent: Pixelwise<'_>, (dc, x, y): (Hdc, Coord, Coord)) -> Result<Answer, Halt> {
    if let Some(Held { bitmap, index, .. }) = held(lent.table, dc, x, y)? {
        let Some(index) = index else { return Ok(Answer::new(CLR_INVALID)) };
        let Some(Bitmap::Device(device)) = lent.table.bitmap(bitmap) else { return Err(broken("装置のビットマップが無い")) };
        let found = device.pixels.get(index).ok_or_else(|| broken("装置のビットマップの外の画素"))?;
        return Ok(Answer::new(found.colorref()));
    }
    let Spot { target, at } = spot(lent.table, dc, Point { x: x.0, y: y.0 }, lent.bits)?;
    let Some(at) = at else { return Ok(Answer::new(CLR_INVALID)) };
    if matches!(target.pixels, Pixels::Window { pane: Pane::Whole(_), .. }) {
        return Err(refused(Gdi32Case::WholeWindowRead));
    }
    let band = band_of(&target.pixels, at).map_err(drawn)?;
    let bytes = read(lent.table, &mut lent.guest, &target.pixels, band).map_err(drawn)?;
    let coord = |value: i64| u32::try_from(value).map_err(|_| broken("面の外の画素"));
    let raw = band.get(&bytes, Point { x: coord(at.left)?, y: coord(at.top)? }).ok_or_else(|| broken("帯の外の画素"))?;
    let found = from_raw(raw, target.pixels.layout().depth(), target.pixels.palette()).ok_or_else(|| refused(Gdi32Case::PixelOutsideColorTable))?;
    Ok(Answer::new(found.colorref()))
}
