//! ペンの位置: `MoveToEx`・`GetCurrentPositionEx`。
//!
//! メタファイルの DC は位置を記録に覚える。前の位置を返すのは EMF だけである。

use sake_winapi::args::{Coord, RecordableDc};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::Hgdi;
use super::calls::point_bytes;
use crate::cases::Gdi32Case;
use crate::metafile::{Format, Recording};
use crate::state::DcState;

#[cfg(test)]
mod tests;

/// ペンの位置を持つもの。
pub trait Pens {
    /// メタファイルの DC の記録。メタファイルの DC でなければ `None`。
    fn recording(&mut self, dc: Hgdi) -> Option<&mut Recording>;

    /// DC の状態。DC でなければ `None`。
    fn state_mut(&mut self, dc: Hgdi) -> Option<&mut DcState>;
}

/// ペンの位置の関数の借りる状態。
pub struct Positions<'a> {
    /// DC の表。
    pub dcs: &'a mut dyn Pens,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

fn not_dc() -> Halt {
    Halt::Refused(Gdi32Case::NotDc.into())
}

/// `MoveToEx`: 位置を (`x`, `y`) にし、`old` が NULL でなければ、替える前に前の位置を書く。
///
/// NULL の DC は ERROR_INVALID_HANDLE で FALSE。最後のエラーは変えない。
///
/// # Errors
///
/// NULL でも DC でもないハンドル。書けない `old` は呼び手のアクセス違反で、何も変えない。
pub fn move_to_ex(lent: Positions<'_>, (dc, x, y, old): (RecordableDc, Coord, Coord, Va)) -> Result<Answer, Halt> {
    let Positions { dcs, mut guest } = lent;
    let handle = Hgdi(dc.0);
    let to = sake_geom::Point { x: x.0, y: y.0 };
    if let Some(recording) = dcs.recording(handle) {
        let format = recording.format();
        let previous = recording.drawing_mut().move_to(to);
        if format == Format::Enhanced && old.get() != 0 {
            guest.write(old, &point_bytes(previous))?;
        }
        return Ok(Answer::new(1));
    }
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    let state = dcs.state_mut(handle).ok_or_else(not_dc)?;
    if old.get() != 0 {
        let [x0, y0] = state.place().logical();
        guest.write(old, &point_bytes(sake_geom::Point { x: x0, y: y0 }))?;
    }
    state.reach([x.0, y.0]);
    state.path.lift();
    state.pen.restart();
    Ok(Answer::new(1))
}

/// `GetCurrentPositionEx`: 位置を `out` へ書く。最後のエラーは変えない。
///
/// WMF の DC は ERROR_INVALID_PARAMETER で FALSE。
///
/// # Errors
///
/// DC でないハンドル、NULL の `out`。書けない `out` は呼び手のアクセス違反。
pub fn get_current_position_ex(lent: Positions<'_>, (dc, out): (RecordableDc, Va)) -> Result<Answer, Halt> {
    let Positions { dcs, mut guest } = lent;
    let handle = Hgdi(dc.0);
    let position = match dcs.recording(handle) {
        Some(Recording::Windows(_)) => return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
        Some(Recording::Enhanced(drawing, _)) => drawing.position(),
        None => {
            let state = dcs.state_mut(handle).ok_or_else(not_dc)?;
            state.ask_position();
            let [x, y] = state.place().logical();
            sake_geom::Point { x, y }
        }
    };
    if out.get() == 0 {
        return Err(Halt::Refused(Gdi32Case::NullOut.into()));
    }
    guest.write(out, &point_bytes(position))?;
    Ok(Answer::new(1))
}
