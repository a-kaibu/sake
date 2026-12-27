//! ペンとブラシを作る関数 (gdi32 の `CreatePen`・`CreateSolidBrush` の類、guest/stock.golden・guest/x64tools.golden)。

#[cfg(test)]
mod tests;

use kome::Resource;
use sake_raster::gdi::styled::UserRuns;
use sake_winapi::args::{Color, Extent, Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Ptr, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Brush, Pen, Tool, Tools};
use crate::cases::Gdi32Case;
use crate::colorref::ColorRef;
use crate::extpen::{self, Asked, Request, Styles};

/// BS_SOLID。
const BS_SOLID: u32 = 0;
/// BS_NULL。
const BS_NULL: u32 = 1;

/// 道具の表とゲストのメモリ。
pub struct Making<'a> {
    /// 道具の表。
    pub tools: &'a mut dyn Tools,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `tool` を登録してハンドルを返す (最後のエラーは変えない)。
fn added(tools: &mut dyn Tools, tool: Tool) -> Result<Answer, Halt> {
    let handle = tools.add(tool).ok_or(Halt::Exhausted(Resource::Objects))?;
    Ok(Answer::new(handle.0))
}

/// 測った規則のペンを作って登録する。測っていない線の種類は扱わない。
fn made(tools: &mut dyn Tools, style: u32, width: i32, color: u32) -> Result<Answer, Halt> {
    let pen = Pen::made(style, width, ColorRef::new(color)).ok_or(Halt::Refused(Gdi32Case::UnmeasuredLineStyle.into()))?;
    added(tools, Tool::Pen(pen))
}

/// LOGBRUSH の形と色。幅で違うのはこの後ろのハッチだけ。4 GiB から先の番地は扱わない。
fn log_brush(guest: &mut Guest<'_>, at: Ptr) -> Result<[u32; 2], Halt> {
    let at = at.near().ok_or(Halt::Refused(Gdi32Case::UnreadableItem.into()))?;
    let [s0, s1, s2, s3, c0, c1, c2, c3, ..] = guest.read::<12>(at)?;
    Ok([u32::from_le_bytes([s0, s1, s2, s3]), u32::from_le_bytes([c0, c1, c2, c3])])
}

/// `CreatePen`
///
/// # Errors
///
/// 測っていない線の種類と、ハンドルが尽きたとき。
pub fn create_pen(tools: &mut dyn Tools, (style, width, color): (Flags, Extent, Color)) -> Result<Answer, Halt> {
    made(tools, style.0, width.0, color.0)
}

/// `CreatePenIndirect`。LOGPEN の太さの y は読まない。
///
/// # Errors
///
/// 読めない LOGPEN は access violation。測っていない線の種類と、ハンドルが尽きたとき。
pub fn create_pen_indirect(mut state: Making<'_>, (logical,): (Va,)) -> Result<Answer, Halt> {
    let [s0, s1, s2, s3, w0, w1, w2, w3, _, _, _, _, c0, c1, c2, c3] = state.guest.read::<16>(logical)?;
    made(state.tools, u32::from_le_bytes([s0, s1, s2, s3]), i32::from_le_bytes([w0, w1, w2, w3]), u32::from_le_bytes([c0, c1, c2, c3]))
}

/// `ExtCreatePen`。引数の受け方とできるペンの形は [`extpen`]。
///
/// # Errors
///
/// 読めない番地は access violation。単色でないブラシと、ハンドルが尽きたとき。
pub fn ext_create_pen(mut state: Making<'_>, (style, width, brush, count, given): (Flags, Extent, Ptr, Number, Va)) -> Result<Answer, Halt> {
    let invalid = Answer::fail(WinError::INVALID_PARAMETER, 0);
    let user = match extpen::styles(Request { style: style.0, count: count.0, given: given.get() != 0 }) {
        Styles::Unused => UserRuns::NONE,
        Styles::Silent => return Ok(Answer::new(0)),
        Styles::Invalid => return Ok(invalid),
        Styles::Read { bytes } => {
            let mut words = vec![0; bytes];
            for (at, word) in (given.get()..).step_by(4).zip(words.chunks_mut(4)) {
                let read = state.guest.read::<4>(Va::new(at))?;
                for (into, byte) in word.iter_mut().zip(read) {
                    *into = byte;
                }
            }
            let Some(user) = extpen::runs(style.0, &words) else { return Ok(invalid) };
            user
        }
    };
    let [kind, color] = log_brush(&mut state.guest, brush)?;
    if kind != BS_SOLID {
        return Err(Halt::Refused(Gdi32Case::NonSolidBrush.into()));
    }
    let Some(shape) = extpen::shape(Asked { style: style.0, width: width.0 }) else { return Ok(invalid) };
    let color = if shape.drawn { color } else { 0 };
    added(state.tools, Tool::Pen(Pen { style: shape.style, width: shape.width, color: ColorRef::new(color), ext: shape.drawn, user }))
}

/// `CreateSolidBrush`
///
/// # Errors
///
/// ハンドルが尽きたとき。
pub fn create_solid_brush(tools: &mut dyn Tools, (color,): (Color,)) -> Result<Answer, Halt> {
    added(tools, Tool::Brush(Brush::Solid(ColorRef::new(color.0))))
}

/// `CreateHatchBrush`。負の形は NULL、6 も作れる (guest/gdihatch.golden)。
///
/// # Errors
///
/// ハンドルが尽きたとき。
pub fn create_hatch_brush(tools: &mut dyn Tools, (style, color): (Flags, Color)) -> Result<Answer, Halt> {
    if style.0.cast_signed() < 0 {
        return Ok(Answer::new(0));
    }
    added(tools, Tool::Brush(Brush::Hatch(ColorRef::new(color.0), style.0)))
}

/// `CreateBrushIndirect`。BS_SOLID はハッチを覚えず、BS_NULL は標準の NULL_BRUSH。
///
/// # Errors
///
/// 読めない LOGBRUSH は access violation。他の形と、ハンドルが尽きたとき。
pub fn create_brush_indirect(mut state: Making<'_>, (brush,): (Ptr,)) -> Result<Answer, Halt> {
    let [kind, color] = log_brush(&mut state.guest, brush)?;
    match kind {
        BS_SOLID => added(state.tools, Tool::Brush(Brush::Solid(ColorRef::new(color)))),
        BS_NULL => Ok(Answer::new(state.tools.null_brush().0)),
        _ => Err(Halt::Refused(Gdi32Case::OtherBrushStyle.into())),
    }
}
