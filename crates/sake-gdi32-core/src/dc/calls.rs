//! DC の属性を置いて読む関数 (gdi32 の `SetBkColor`・`GetBkColor` の類)。
//!
//! 属性は値を確かめずに覚え、前の値を返す。NULL の DC は失敗の値を返す。最後のエラーは関数ごとに違う: 置く関数は ERROR_INVALID_HANDLE
//! (SetTextCharacterExtra は ERROR_INVALID_PARAMETER、SetArcDirection は変えない)、読む関数は変えない。色と向きは ERROR_INVALID_PARAMETER
//! (SetLayout の NULL だけは ERROR_INVALID_HANDLE)。実機の記録は guest/x64dc.golden・guest/dcget.golden・guest/dcstate.golden・
//! guest/dcattr.golden。

#[cfg(test)]
pub(crate) mod tests;

use sake_geom::Point;
use sake_winapi::args::{Color, Coord, Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE, Word};

use super::{Attributes, Dcs, Value};
use crate::cases::Gdi32Case;

/// CLR_INVALID と GDI_ERROR。
const INVALID: u32 = 0xFFFF_FFFF;
/// 文字の間隔の失敗の値。
const NO_EXTRA: u32 = 0x8000_0000;

/// NULL でない DC の属性。DC でないハンドルは扱わない。
fn attributes(dcs: &mut dyn Dcs, dc: Hdc) -> Result<&mut Attributes, Halt> {
    dcs.attributes_mut(dc).ok_or(Halt::Refused(Gdi32Case::NotDc.into()))
}

/// NULL の DC の答え。
const fn no_dc(value: u32) -> Answer {
    Answer::fail(WinError::INVALID_HANDLE, value)
}

/// 属性を置いて前の値を返す。NULL の DC は `fail`。
fn set(dcs: &mut dyn Dcs, dc: Hdc, which: Value, value: u32, fail: u32) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(no_dc(fail));
    }
    Ok(Answer::new(attributes(dcs, dc)?.replace(which, value)))
}

/// 属性を読む。NULL の DC は最後のエラーを変えずに `fail`。
fn get(dcs: &mut dyn Dcs, dc: Hdc, which: Value, fail: u32) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(fail));
    }
    Ok(Answer::new(attributes(dcs, dc)?.word(which)))
}

macro_rules! setters {
    ($($(#[$doc:meta])* $name:ident($kind:ty) = $which:ident, $fail:expr;)+) => {$(
        $(#[$doc])*
        ///
        /// # Errors
        ///
        /// DC でも NULL でもないハンドル。
        pub fn $name(dcs: &mut dyn Dcs, (dc, value): (Hdc, $kind)) -> Result<Answer, Halt> {
            set(dcs, dc, Value::$which, value.0, $fail)
        }
    )+};
}

macro_rules! getters {
    ($($(#[$doc:meta])* $name:ident = $which:ident, $fail:expr;)+) => {$(
        $(#[$doc])*
        ///
        /// # Errors
        ///
        /// DC でも NULL でもないハンドル。
        pub fn $name(dcs: &mut dyn Dcs, (dc,): (Hdc,)) -> Result<Answer, Halt> {
            get(dcs, dc, Value::$which, $fail)
        }
    )+};
}

setters! {
    /// `SetBkColor`
    set_bk_color(Color) = Background, INVALID;
    /// `SetBkMode`
    set_bk_mode(Number) = Mode, 0;
    /// `SetStretchBltMode`
    set_stretch_blt_mode(Number) = Stretch, 0;
    /// `SetPolyFillMode`
    set_poly_fill_mode(Number) = Polyfill, 0;
    /// `SetROP2`
    set_rop2(Number) = Rop2, 0;
    /// `SetTextColor`
    set_text_color(Color) = Text, INVALID;
    /// `SetTextAlign`
    set_text_align(Number) = Align, INVALID;
}

getters! {
    /// `GetBkColor`
    get_bk_color = Background, INVALID;
    /// `GetTextColor`
    get_text_color = Text, INVALID;
    /// `GetBkMode`
    get_bk_mode = Mode, 0;
    /// `GetROP2`
    get_rop2 = Rop2, 0;
    /// `GetStretchBltMode`
    get_stretch_blt_mode = Stretch, 0;
    /// `GetPolyFillMode`
    get_poly_fill_mode = Polyfill, 0;
    /// `GetTextAlign`
    get_text_align = Align, INVALID;
}

/// DC の色か向きを置いて前の値を返す。DC でないハンドルは `error` で 0xFFFFFFFF。
fn keep(dcs: &mut dyn Dcs, dc: Hdc, which: Value, value: u32, error: WinError) -> Answer {
    match dcs.attributes_mut(dc) {
        Some(attributes) => Answer::new(attributes.replace(which, value)),
        None => Answer::fail(error, INVALID),
    }
}

/// DC の色か向きを読む。DC でないハンドルは ERROR_INVALID_PARAMETER で 0xFFFFFFFF。
fn kept(dcs: &dyn Dcs, dc: Hdc, which: Value) -> Answer {
    match dcs.attributes(dc) {
        Some(attributes) => Answer::new(attributes.word(which)),
        None => Answer::fail(WinError::INVALID_PARAMETER, INVALID),
    }
}

/// `SetDCBrushColor`
///
/// # Errors
///
/// 無い。
pub fn set_dc_brush_color(dcs: &mut dyn Dcs, (dc, color): (Hdc, Color)) -> Result<Answer, Halt> {
    Ok(keep(dcs, dc, Value::BrushColor, color.0, WinError::INVALID_PARAMETER))
}

/// `GetDCBrushColor`
///
/// # Errors
///
/// 無い。
pub fn get_dc_brush_color(dcs: &mut dyn Dcs, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    Ok(kept(dcs, dc, Value::BrushColor))
}

/// `SetDCPenColor`
///
/// # Errors
///
/// 無い。
pub fn set_dc_pen_color(dcs: &mut dyn Dcs, (dc, color): (Hdc, Color)) -> Result<Answer, Halt> {
    Ok(keep(dcs, dc, Value::PenColor, color.0, WinError::INVALID_PARAMETER))
}

/// `GetDCPenColor`
///
/// # Errors
///
/// 無い。
pub fn get_dc_pen_color(dcs: &mut dyn Dcs, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    Ok(kept(dcs, dc, Value::PenColor))
}

/// `SetLayout`。NULL の DC だけは ERROR_INVALID_HANDLE。
///
/// # Errors
///
/// 無い。
pub fn set_layout(dcs: &mut dyn Dcs, (dc, layout): (Hdc, Number)) -> Result<Answer, Halt> {
    let error = if dc.0 == 0 { WinError::INVALID_HANDLE } else { WinError::INVALID_PARAMETER };
    Ok(keep(dcs, dc, Value::Layout, layout.0, error))
}

/// `GetLayout`
///
/// # Errors
///
/// 無い。
pub fn get_layout(dcs: &mut dyn Dcs, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    Ok(kept(dcs, dc, Value::Layout))
}

/// `SetTextCharacterExtra`。負の間隔も覚える。NULL の DC は ERROR_INVALID_PARAMETER。
///
/// # Errors
///
/// DC でも NULL でもないハンドル。
pub fn set_text_character_extra(dcs: &mut dyn Dcs, (dc, extra): (Hdc, Number)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, NO_EXTRA));
    }
    let previous = attributes(dcs, dc)?.set_extra(i32::from_le_bytes(extra.0.to_le_bytes()));
    Ok(Answer::new(u32::from_le_bytes(previous.to_le_bytes())))
}

/// `GetTextCharacterExtra`
///
/// # Errors
///
/// DC でも NULL でもないハンドル。
pub fn get_text_character_extra(dcs: &mut dyn Dcs, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(NO_EXTRA));
    }
    Ok(Answer::new(u32::from_le_bytes(attributes(dcs, dc)?.extra().to_le_bytes())))
}

/// 円弧の向きの関数の借りる状態。
pub struct Arcs<'a> {
    /// DC の表。
    pub dcs: &'a mut dyn Dcs,
    /// 呼んだプログラムの番地の幅。
    pub width: Word,
}

/// `SetArcDirection`。1 と 2 以外は 0 を返して変えない。最後のエラーは、x64 のプログラムには ERROR_INVALID_PARAMETER を置き、32 ビットの
/// プログラムには変えない (guest/x64dc.golden と guest/dcget.golden)。NULL の DC はどちらも変えずに 0。
///
/// # Errors
///
/// DC でも NULL でもないハンドル。
pub fn set_arc_direction(state: Arcs<'_>, (dc, direction): (Hdc, Number)) -> Result<Answer, Halt> {
    let Arcs { dcs, width } = state;
    if dc.0 == 0 {
        return Ok(Answer::new(0));
    }
    Ok(match attributes(dcs, dc)?.set_arc_direction(direction.0) {
        Some(previous) => Answer::new(previous),
        None => match width {
            Word::Narrow => Answer::new(0),
            Word::Wide => Answer::fail(WinError::INVALID_PARAMETER, 0),
        },
    })
}

/// `GetArcDirection`。NULL の DC は最後のエラーを変えずに 0。
///
/// # Errors
///
/// DC でも NULL でもないハンドル。
pub fn get_arc_direction(dcs: &mut dyn Dcs, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(0));
    }
    Ok(Answer::new(attributes(dcs, dc)?.arc_direction()))
}

/// ブラシの原点の関数の借りる状態。
pub struct Origin<'a> {
    /// DC の表。
    pub dcs: &'a mut dyn Dcs,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// POINT の 8 バイト。
#[must_use]
pub const fn point_bytes(Point { x, y }: Point<i32>) -> [u8; 8] {
    let [x0, x1, x2, x3] = x.to_le_bytes();
    let [y0, y1, y2, y3] = y.to_le_bytes();
    [x0, x1, x2, x3, y0, y1, y2, y3]
}

/// `SetBrushOrgEx`。`old` が NULL でなければ、替える前に前の原点を書く (書けなければ何も変えない)。
///
/// # Errors
///
/// 書けない `old`。
pub fn set_brush_org_ex(state: Origin<'_>, (dc, x, y, old): (Hdc, Coord, Coord, Va)) -> Result<Answer, Halt> {
    let Origin { dcs, mut guest } = state;
    if dc.0 == 0 {
        return Ok(no_dc(FALSE));
    }
    let Some(attributes) = dcs.attributes_mut(dc) else { return Ok(no_dc(FALSE)) };
    if old.get() != 0 {
        let [x, y] = attributes.brush_origin().told();
        guest.write(old, &point_bytes(Point { x, y }))?;
    }
    attributes.place_brush([x.0, y.0]);
    Ok(Answer::new(TRUE))
}

/// `GetBrushOrgEx`。DC でないハンドルは FALSE と `ERROR_INVALID_PARAMETER` (guest/smalldc.golden)。
///
/// # Errors
///
/// DC の NULL の出力先、書けない出力先。
pub fn get_brush_org_ex(state: Origin<'_>, (dc, out): (Hdc, Va)) -> Result<Answer, Halt> {
    let Origin { dcs, mut guest } = state;
    let Some(attributes) = dcs.attributes_mut(dc) else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)) };
    let [x, y] = attributes.brush_origin().told();
    if out.get() == 0 {
        return Err(Halt::Refused(Gdi32Case::NullOut.into()));
    }
    guest.write(out, &point_bytes(Point { x, y }))?;
    Ok(Answer::new(TRUE))
}
