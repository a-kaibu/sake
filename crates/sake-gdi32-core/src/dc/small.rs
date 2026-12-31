//! DC の小さな関数: `SetMapperFlags`・`GetAspectRatioFilterEx`・`Get/SetColorAdjustment`・`CancelDC`・`UpdateColors`・
//! `FixBrushOrgEx` (CI の Windows の guest/smalldc.golden)。メモリ DC と画面の DC は同じ答えになる。

mod adjustment;
#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_winapi::args::{Coord, Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::Attributes;
use super::calls::Origin;
use crate::cases::Gdi32Case;
pub use adjustment::ColorAdjustment;

/// GDI_ERROR。
const GDI_ERROR: u32 = 0xFFFF_FFFF;
/// `ASPECT_FILTERING`。`SetMapperFlags` が受ける旗はこれだけ。
const ASPECT_FILTERING: u32 = 1;
/// 画面の 1 インチの画素の数 (`GetDeviceCaps` の `LOGPIXELSX`・`LOGPIXELSY`)。
const PIXELS_PER_INCH: u32 = 96;
/// HALFTONE。
const HALFTONE: u32 = 4;

/// この module の関数が置く属性。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Small {
    mapper: u32,
    adjustment: ColorAdjustment,
}

impl Small {
    /// 作った DC の値: 旗は 0、色調整はそのまま写すもの。
    pub const INITIAL: Self = Self { mapper: 0, adjustment: ColorAdjustment::NEUTRAL };
}

impl Attributes {
    /// 描くときの伸縮の形。色調整を変えた DC の HALFTONE は、調整した色が測れていないので描かない。
    ///
    /// # Errors
    ///
    /// 色調整を変えた DC の HALFTONE。
    pub fn drawing_stretch(&self) -> Result<u32, Gdi32Case> {
        if self.stretch == HALFTONE && self.small.adjustment != ColorAdjustment::NEUTRAL {
            return Err(Gdi32Case::HalftoneAdjusted);
        }
        Ok(self.stretch)
    }
}

/// `FixBrushOrgEx`: 何もせず FALSE。最後のエラーも出力先も変えない。
///
/// # Errors
///
/// 無い。
pub const fn fix_brush_org_ex(_: Origin<'_>, _: (Hdc, Coord, Coord, Va)) -> Result<Answer, Halt> {
    Ok(Answer::new(FALSE))
}

/// `SetMapperFlags`: 0 か `ASPECT_FILTERING` を置いて前の値を返す。DC でないハンドルと他の値は `ERROR_INVALID_PARAMETER`。
///
/// # Errors
///
/// 無い。
pub fn set_mapper_flags(state: Origin<'_>, (dc, flags): (Hdc, Number)) -> Result<Answer, Halt> {
    let refused = Answer::fail(WinError::INVALID_PARAMETER, GDI_ERROR);
    let Some(attributes) = state.dcs.attributes_mut(dc) else { return Ok(refused) };
    if flags.0 > ASPECT_FILTERING {
        return Ok(refused);
    }
    Ok(Answer::new(std::mem::replace(&mut attributes.small.mapper, flags.0)))
}

/// DC の属性から作ったバイトを `out` に書いて TRUE。DC でないハンドルと NULL の出力先は FALSE で、最後のエラーは変えない。
fn told<const N: usize>(state: Origin<'_>, (dc, out): (Hdc, Va), bytes: fn(Small) -> [u8; N]) -> Result<Answer, Halt> {
    let Origin { dcs, mut guest } = state;
    let Some(attributes) = dcs.attributes_mut(dc) else { return Ok(Answer::new(FALSE)) };
    if out.get() == 0 {
        return Ok(Answer::new(FALSE));
    }
    guest.write(out, &bytes(attributes.small))?;
    Ok(Answer::new(TRUE))
}

/// `GetAspectRatioFilterEx` の `SIZE`: 旗が `ASPECT_FILTERING` なら画面の画素の密度、0 なら (0, 0)。
const fn aspect(small: Small) -> [u8; 8] {
    let side = if small.mapper == ASPECT_FILTERING { PIXELS_PER_INCH } else { 0 };
    let [a, b, c, d] = side.to_le_bytes();
    [a, b, c, d, a, b, c, d]
}

/// `GetAspectRatioFilterEx` ([`aspect`])。
///
/// # Errors
///
/// 書けない出力先。
pub fn get_aspect_ratio_filter_ex(state: Origin<'_>, call: (Hdc, Va)) -> Result<Answer, Halt> {
    told(state, call, aspect)
}

/// `CancelDC`: DC なら TRUE (待っている描画は無い)。他は `ERROR_INVALID_HANDLE`。
///
/// # Errors
///
/// 無い。
pub fn cancel_dc(state: Origin<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    Ok(match state.dcs.attributes_mut(dc) {
        Some(_) => Answer::new(TRUE),
        None => Answer::fail(WinError::INVALID_HANDLE, FALSE),
    })
}

/// `UpdateColors`: 画面は直接色でパレットの変化を写し直すものが無いので、どの DC でも 0。
///
/// # Errors
///
/// 無い。
pub const fn update_colors(_: Origin<'_>, _: (Hdc,)) -> Result<Answer, Halt> {
    Ok(Answer::new(FALSE))
}

/// `GetColorAdjustment`: 24 バイトを書く。
///
/// # Errors
///
/// 書けない出力先。
pub fn get_color_adjustment(state: Origin<'_>, call: (Hdc, Va)) -> Result<Answer, Halt> {
    told(state, call, |small| small.adjustment.bytes())
}

/// `SetColorAdjustment`: 範囲の中の値を置いて TRUE。DC でないハンドルは `ERROR_INVALID_HANDLE`。NULL と範囲の外の値は何も
/// 変えず FALSE で、最後のエラーは変えない。
///
/// # Errors
///
/// 読めない入力。
pub fn set_color_adjustment(state: Origin<'_>, (dc, input): (Hdc, Va)) -> Result<Answer, Halt> {
    let Origin { dcs, mut guest } = state;
    let Some(attributes) = dcs.attributes_mut(dc) else { return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)) };
    if input.get() == 0 {
        return Ok(Answer::new(FALSE));
    }
    let Some(adjustment) = ColorAdjustment::parse(guest.read(input)?) else { return Ok(Answer::new(FALSE)) };
    attributes.small.adjustment = adjustment;
    Ok(Answer::new(TRUE))
}
