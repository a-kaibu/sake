//! アルファとキーの転送: `GdiAlphaBlend`・`GdiTransparentBlt` と、同じ答えの msimg32 の `AlphaBlend`・`TransparentBlt`。
//!
//! 全て Windows 実機 (guest/msimg.golden・guest/gdiblend.golden・guest/gditrans.golden) で測った。
//! - 転送先は DC の原点と clip に従う。転送元は DC の原点に従い、clip は見ない。
//! - 転送元の矩形が転送元のビットマップからはみ出れば、何も描かずに `ERROR_INVALID_PARAMETER`。転送先は clip で切るだけ。
//! - 画素の合わせ方と伸縮の番号と書き込みは [`crate::blend`]。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Blend, Color, Coord, Extent, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use super::dib::Blitting;
use super::transfer::{Placed, refused, source_target};
use super::{device_point, draw_target};
use crate::blend::{Blended, Cells, Extents, Formula, Sizes, channels};
use crate::blt::{Mix, Placing, source_pixels};
use crate::canvas::{Pixels, Target};
use crate::cases::Gdi32Case;
use crate::clipping::{Table, drawn};
use crate::colorref::ColorRef;
use crate::paint::signed_area;
use crate::state::Format;
use crate::surface::{Area, Depth, Rgb};

/// TRUE。
const TRUE: u32 = 1;
/// FALSE。
const FALSE: u32 = 0;

/// 引数の誤りの答え。
const INVALID: Answer = Answer::fail(WinError::INVALID_PARAMETER, FALSE);

/// 転送元の画素のアルファだけで、転送先に重ねた画素 (青・緑・赤・上の 8 ビット)。定数が 255 の [`Formula::Covered`]。
#[must_use]
pub fn over(source: [u8; 4], target: [u8; 4]) -> [u8; 4] {
    Formula::Covered(0xFF).mixed(Cells { source, target }).absent(Absent::Omitted, target)
}

/// 面の画素が、測った形式 (32・24 ビット、16 ビットの 5-5-5、画面と互換のビットマップ、ウィンドウ) か。32 ビットなら真。
fn has_top(pixels: &Pixels) -> Result<bool, Halt> {
    if matches!(pixels, Pixels::Device { format: Format::Mono, .. }) {
        return Err(refused(Gdi32Case::BlendSurface));
    }
    match pixels.layout().depth() {
        Depth::Rgb32 => Ok(true),
        Depth::Rgb24 | Depth::Rgb555 => Ok(false),
        Depth::Rgb565 | Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => Err(refused(Gdi32Case::BlendSurface)),
    }
}

/// 転送先と転送元の、測った形式の面。
struct Surfaces {
    target: Target,
    source: Target,
    /// 転送元が画素ごとのアルファを持つ形式か。
    has_alpha: bool,
}

/// 転送先の DC `dc` と転送元の DC `source_dc` の面。
fn surfaces(table: &dyn Table, dc: Hdc, source_dc: Hdc) -> Result<Surfaces, Halt> {
    let target = draw_target(table, dc)?;
    let source = source_target(table, source_dc)?;
    has_top(&target.pixels)?;
    let has_alpha = has_top(&source.pixels)?;
    Ok(Surfaces { target, source, has_alpha })
}

/// 転送の矩形: 転送先の論理の矩形と、転送元の論理の矩形。大きさは全て正。
struct Place {
    to: Placed,
    from: Placed,
}

/// 転送元の矩形を読み、[`Blended::draw`] で転送先へ書く。転送元の矩形が面をはみ出れば何も描かずに `ERROR_INVALID_PARAMETER`。
fn transfer(lent: Blitting<'_>, surfaces: &Surfaces, Place { to, from }: &Place, formula: Formula) -> Result<Answer, Halt> {
    let Surfaces { target, source, .. } = surfaces;
    let at = device_point(target, to.x.0, to.y.0)?;
    let area = signed_area(at, Size { width: to.width.0, height: to.height.0 });
    let taken_at = device_point(source, from.x.0, from.y.0)?;
    let size = Size { width: from.width.0.cast_unsigned(), height: from.height.0.cast_unsigned() };
    let taken = Area::at(taken_at, Size { width: i64::from(size.width), height: i64::from(size.height) });
    if taken.intersect(source.pixels.layout().bounds()) != taken {
        return Ok(INVALID);
    }
    let depth = source.pixels.layout().depth();
    let mut guest = Guest::new(&mut *lent.memory, lent.process);
    let raws = source_pixels(lent.table, &mut guest, &source.pixels, taken, (&source.pixels, Mix::Same, Placing::Copied)).map_err(drawn)?;
    let mut pixels = Vec::with_capacity(raws.len());
    for raw in raws {
        pixels.push(channels(raw, depth).ok_or(Halt::Broken(Broken::State("直接の色の画素")))?);
    }
    Blended { pixels: &pixels, size, formula }.draw(lent.table, &mut guest, target, area).map_err(drawn)?;
    Ok(Answer::new(TRUE))
}

/// NULL の DC の答え。NULL の転送元は最後のエラーを変えずに FALSE、NULL でない転送元に NULL の転送先は `ERROR_INVALID_HANDLE`。
const fn null_answer(dc: Hdc, source_dc: Hdc) -> Option<Answer> {
    if source_dc.0 == 0 {
        return Some(Answer::new(FALSE));
    }
    if dc.0 == 0 { Some(Answer::fail(WinError::INVALID_HANDLE, FALSE)) } else { None }
}

/// 転送の大きさの区分。
const fn sizes(to: &Placed, from: &Placed) -> Sizes {
    Extents { target: Size { width: to.width.0, height: to.height.0 }, source: Size { width: from.width.0, height: from.height.0 } }.sizes()
}

/// `AlphaBlend` と `GdiAlphaBlend`: 転送元の画素をアルファで転送先に混ぜる。`blend` は BLENDFUNCTION の 4 バイト。
///
/// `AC_SRC_OVER` でない演算、`AC_SRC_ALPHA` と 0 でない形式、負の大きさ、はみ出た転送元の矩形、32 ビットでない転送元の画素ごとの
/// アルファは、何も描かずに `ERROR_INVALID_PARAMETER` で FALSE。0 の大きさは何も描かずに TRUE。
///
/// # Errors
///
/// NULL でない DC でないハンドル、混ぜられない面、ウィンドウの画素ごとのアルファ (Windows で測っていない)、読み書きできない帯。
pub fn alpha_blend(
    lent: Blitting<'_>,
    (dc, x, y, width, height, source_dc, sx, sy, swidth, sheight, blend): (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Blend),
) -> Result<Answer, Halt> {
    if let Some(answer) = null_answer(dc, source_dc) {
        return Ok(answer);
    }
    let [operation, _, constant, format] = blend.0.to_le_bytes();
    let place = Place { to: Placed { x, y, width, height }, from: Placed { x: sx, y: sy, width: swidth, height: sheight } };
    let sizes = sizes(&place.to, &place.from);
    if operation != 0 || format > 1 || sizes == Sizes::Negative {
        return Ok(INVALID);
    }
    if sizes == Sizes::Empty {
        return Ok(Answer::new(TRUE));
    }
    let surfaces = surfaces(lent.table, dc, source_dc)?;
    let per_pixel = format == 1;
    if per_pixel && !surfaces.has_alpha {
        return Ok(INVALID);
    }
    if per_pixel && matches!(surfaces.source.pixels, Pixels::Window { .. }) {
        return Err(refused(Gdi32Case::WindowAlpha));
    }
    let formula = if per_pixel { Formula::Covered(constant) } else { Formula::Faded(constant) };
    transfer(lent, &surfaces, &place, formula)
}

/// `TransparentBlt` と `GdiTransparentBlt`: キーの色 `key` でない画素だけを写す。キーは転送元の DC のパレットで読む。
///
/// 0 か負の大きさは最後のエラーを変えずに FALSE、はみ出た転送元の矩形は `ERROR_INVALID_PARAMETER` で FALSE。
///
/// # Errors
///
/// NULL でない DC でないハンドル、混ぜられない面、読めない色、読み書きできない帯。
pub fn transparent_blt(
    lent: Blitting<'_>,
    (dc, x, y, width, height, source_dc, sx, sy, swidth, sheight, key): (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Color),
) -> Result<Answer, Halt> {
    if let Some(answer) = null_answer(dc, source_dc) {
        return Ok(answer);
    }
    let place = Place { to: Placed { x, y, width, height }, from: Placed { x: sx, y: sy, width: swidth, height: sheight } };
    if sizes(&place.to, &place.from) != Sizes::Full {
        return Ok(Answer::new(FALSE));
    }
    let surfaces = surfaces(lent.table, dc, source_dc)?;
    let entries = lent.table.palette(surfaces.source.dc.palette).ok_or(Halt::Broken(Broken::State("DC の選んでいるパレットが無い")))?;
    let Rgb { red, green, blue } = ColorRef::new(key.0).color(entries, &[]).map_err(|outside| refused(Gdi32Case::from(outside)))?;
    transfer(lent, &surfaces, &place, Formula::Except([blue, green, red]))
}
