//! 領域のオブジェクトを調べて書き換える関数 (`CombineRgn` の類、guest/gdirgn.golden・guest/gdiclip.golden・guest/x64rgn.golden)。
//!
//! NULL のハンドルは 0 を返す。x64 のプログラムには CombineRgn・PtInRegion・GetRegionData が最後のエラーを ERROR_INVALID_HANDLE にし
//! (CombineRgn の知らないモードは ERROR_INVALID_PARAMETER)、32 ビットのプログラムと他の関数は変えない (guest/x64rgn.golden と
//! guest/rgnget.golden)。領域でないハンドルは扱わない。

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_raster::gdi::map::Bits;
use sake_raster::gdi::region::{Area, Held, Mode, combine_scanline};
use sake_raster::geom::Point;
use sake_winapi::args::{Coord, DataLength, Hrgn, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::make::{Shaping, words};
use super::{Regions, complexity, data_len, ordered_box, rect_bytes, region_data};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;

/// 領域の表と、呼んだプログラムの幅。
pub struct Asking<'a> {
    /// 領域の表。
    pub regions: &'a mut dyn Regions,
    /// 呼んだプログラムの幅。
    pub bits: Bits,
}

/// 0 の答え。x64 のプログラムには最後のエラーを `error` にする。
const fn refused(bits: Bits, error: WinError) -> Answer {
    match bits {
        Bits::Wide => Answer::fail(error, 0),
        Bits::Narrow => Answer::new(0),
    }
}

/// 領域 `handle`。
fn held(regions: &dyn Regions, handle: Hrgn) -> Result<&Held, Halt> {
    regions.region(Hgdi(handle.0)).ok_or(Halt::Refused(Gdi32Case::NotRegion.into()))
}

/// 書き換える領域 `handle`。
fn held_mut(regions: &mut dyn Regions, handle: Hrgn) -> Result<&mut Held, Halt> {
    regions.region_mut(Hgdi(handle.0)).ok_or(Halt::Refused(Gdi32Case::NotRegion.into()))
}

/// 囲む矩形。空の領域は全て 0。
fn bound(region: &Held) -> Area {
    region.bounds().absent(Absent::Empty, Area { left: 0, top: 0, right: 0, bottom: 0 })
}

/// `SetRectRgn`。対角の二点の順は任意で、幅か高さが 0 なら空の領域。
///
/// # Errors
///
/// 領域でないハンドル。
pub fn set_rect_rgn(regions: &mut dyn Regions, (region, left, top, right, bottom): (Hrgn, Coord, Coord, Coord, Coord)) -> Result<Answer, Halt> {
    if region.0 == 0 {
        return Ok(Answer::new(0));
    }
    *held_mut(regions, region)? = sake_raster::gdi::region::Region::rect(ordered_box([left.0, top.0, right.0, bottom.0])).into();
    Ok(Answer::new(1))
}

/// `CombineRgn`。COPY は第二の入力を見ない。必要なハンドルが NULL か知らないモードなら 0。
///
/// # Errors
///
/// 領域でないハンドル。
pub fn combine_rgn(state: Asking<'_>, (into, first, second, mode): (Hrgn, Hrgn, Hrgn, Number)) -> Result<Answer, Halt> {
    let Asking { regions, bits } = state;
    let Some(mode) = Mode::of(mode.0) else { return Ok(refused(bits, WinError::INVALID_PARAMETER)) };
    if into.0 == 0 || first.0 == 0 || (mode != Mode::Copy && second.0 == 0) {
        return Ok(refused(bits, WinError::INVALID_HANDLE));
    }
    let left = held(regions, first)?;
    let combined: Held = if mode == Mode::Copy {
        left.clone()
    } else {
        combine_scanline(left.points().areas(), held(regions, second)?.points().areas(), mode).into()
    };
    let answer = complexity(combined.points());
    *held_mut(regions, into)? = combined;
    Ok(Answer::new(answer))
}

/// `PtInRegion`。左と上は含み、右と下は含まない。
///
/// # Errors
///
/// 領域でないハンドル。
pub fn pt_in_region(state: Asking<'_>, (region, x, y): (Hrgn, Coord, Coord)) -> Result<Answer, Halt> {
    let Asking { regions, bits } = state;
    if region.0 == 0 {
        return Ok(refused(bits, WinError::INVALID_HANDLE));
    }
    let inside = held(regions, region)?.points().contains(Point { x: i64::from(x.0), y: i64::from(y.0) });
    Ok(Answer::new(u32::from(inside)))
}

/// `RectInRegion`。矩形が領域と少しでも重なれば 1。
///
/// # Errors
///
/// 領域でないハンドルと、読めない RECT。
pub fn rect_in_region(mut state: Shaping<'_>, (region, rect): (Hrgn, Va)) -> Result<Answer, Halt> {
    if region.0 == 0 {
        return Ok(Answer::new(0));
    }
    let held = held(state.regions, region)?;
    // NULL の RECT は access violation (Windows 実機)。他の読めない番地は扱わない。
    let bytes = match state.guest.read::<16>(rect) {
        Err(fault) if rect.get() == 0 => return Err(fault),
        read => read.map_err(|_| Halt::Refused(Gdi32Case::UnreadableRect.into()))?,
    };
    Ok(Answer::new(u32::from(held.points().overlaps_rect(ordered_box(words(bytes))))))
}

/// `OffsetRgn`。ずらした後の複雑さを返す。
///
/// # Errors
///
/// 領域でないハンドル。
pub fn offset_rgn(regions: &mut dyn Regions, (region, across, down): (Hrgn, Coord, Coord)) -> Result<Answer, Halt> {
    if region.0 == 0 {
        return Ok(Answer::new(0));
    }
    let held = held_mut(regions, region)?;
    *held = held.offset(Point { x: i64::from(across.0), y: i64::from(down.0) });
    Ok(Answer::new(complexity(held.points())))
}

/// `EqualRgn`。領域は正規の形で持つので、並びの比較で点の一致になる。囲む矩形の下端は比べない。
///
/// # Errors
///
/// 領域でないハンドル。
pub fn equal_rgn(regions: &mut dyn Regions, (first, second): (Hrgn, Hrgn)) -> Result<Answer, Halt> {
    if first.0 == 0 || second.0 == 0 {
        return Ok(Answer::new(0));
    }
    let same = held(regions, first)?.points() == held(regions, second)?.points();
    Ok(Answer::new(u32::from(same)))
}

/// `GetRegionData`。大きさが 0 か NULL の書き先なら必要な大きさ。他は RGNDATA を書いて書いた大きさ。
///
/// # Errors
///
/// 領域でないハンドル、足りない大きさ、書けない書き先。
pub fn get_region_data(mut state: Shaping<'_>, (region, count, data): (Hrgn, DataLength, Va)) -> Result<Answer, Halt> {
    if region.0 == 0 {
        return Ok(refused(state.bits, WinError::INVALID_HANDLE));
    }
    let held = held(state.regions, region)?;
    let size = data_len(u32::clamped(held.points().areas().len()));
    if count.0 == 0 || data.get() == 0 {
        return Ok(Answer::new(size));
    }
    if count.0 < size {
        return Err(Halt::Refused(Gdi32Case::SizeTooSmall.into()));
    }
    let bytes = region_data(held.points().areas(), bound(held));
    state.guest.write(data, &bytes).map_err(|_| Halt::Refused(Gdi32Case::UnwritableOut.into()))?;
    Ok(Answer::new(size))
}

/// `GetRgnBox`。囲む矩形を書いて複雑さを返す。空なら 0 を書いて NULLREGION。
///
/// # Errors
///
/// 領域でないハンドルと、書けない RECT。
pub fn get_rgn_box(mut state: Shaping<'_>, (region, rect): (Hrgn, Va)) -> Result<Answer, Halt> {
    if region.0 == 0 {
        return Ok(Answer::new(0));
    }
    let held = held(state.regions, region)?;
    let bytes = rect_bytes(bound(held));
    // NULL の RECT は access violation (Windows 実機)。他の書けない番地は扱わない。
    match state.guest.write(rect, &bytes) {
        Err(fault) if rect.get() == 0 => return Err(fault),
        written => written.map_err(|_| Halt::Refused(Gdi32Case::UnwritableRect.into()))?,
    }
    Ok(Answer::new(complexity(held.points())))
}
