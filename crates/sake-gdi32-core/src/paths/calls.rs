//! `BeginPath`・`EndPath`・`AbortPath`・`CloseFigure`・`FlattenPath`・`GetPath`・`SetMiterLimit`・`GetMiterLimit`。

#[cfg(test)]
mod tests;

use sake_num::Clamped as _;
use sake_raster::gdi::map::Bits;
use sake_raster::gdi::path::{Bracket, Path, Recording};
use sake_raster::geom::Point;
use sake_winapi::args::{DataLength, Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::Paths;
use crate::cases::Gdi32Case;
use crate::dc::MiterLimit;

/// FALSE。
const FALSE: u32 = 0;
/// TRUE。
const TRUE: u32 = 1;
/// `GetPath` の失敗の答え、-1。
const NO_PATH: u32 = 0xFFFF_FFFF;

/// DC の表と呼んだプログラムの幅。
pub struct Altering<'a> {
    /// DC の表。
    pub dcs: &'a mut dyn Paths,
    /// プログラムの幅。
    pub bits: Bits,
}

/// DC の表とゲストのメモリと呼んだプログラムの幅。
pub struct Reading<'a> {
    /// プログラムの幅。
    pub bits: Bits,
    /// DC の表。
    pub dcs: &'a mut dyn Paths,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// NULL の DC の答え。
const fn null_dc() -> Answer {
    Answer::fail(WinError::INVALID_HANDLE, FALSE)
}

/// 失敗の答え `value`。x64 だけが最後のエラーを `error` にし、32 ビットは変えない。
const fn failed(bits: Bits, error: WinError, value: u32) -> Answer {
    match bits {
        Bits::Wide => Answer::fail(error, value),
        Bits::Narrow => Answer::new(value),
    }
}

/// DC でないハンドル。
fn not_dc() -> Halt {
    Halt::Refused(Gdi32Case::NotDc.into())
}

/// DC `dc` のパスを `change` で替える。真なら TRUE、偽なら FALSE で、x64 は最後のエラーを `ERROR_CAN_NOT_COMPLETE` にする。
fn alter(
    state: Altering<'_>, dc: Hdc, change: impl FnOnce(&mut Bracket) -> bool,
) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(null_dc());
    }
    let path = state.dcs.path_mut(dc).ok_or_else(not_dc)?;
    Ok(if change(path) { Answer::new(TRUE) } else { failed(state.bits, WinError::CAN_NOT_COMPLETE, FALSE) })
}

/// `BeginPath`: 前のパスか記録を捨て、記録を始める。
///
/// # Errors
///
/// DC でないハンドル。
pub fn begin_path(state: Altering<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    alter(state, dc, |path| {
        path.begin();
        true
    })
}

/// `EndPath`: 記録を終えて DC のパスにする。記録の途中でなければ FALSE。
///
/// # Errors
///
/// DC でないハンドル。
pub fn end_path(state: Altering<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    alter(state, dc, Bracket::end)
}

/// `AbortPath`: パスか記録を捨てる。無くても TRUE。
///
/// # Errors
///
/// DC でないハンドル。
pub fn abort_path(state: Altering<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    alter(state, dc, |path| {
        *path = Bracket::None;
        true
    })
}

/// `CloseFigure`: 記録の途中の開いた図形を閉じる。開いた図形が無くても TRUE、記録の途中でなければ FALSE。
///
/// # Errors
///
/// DC でないハンドル。
pub fn close_figure(state: Altering<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    alter(state, dc, |path| path.recording().map(Recording::close).is_some())
}

/// `FlattenPath`: できたパスの曲線を折れ線にする。できたパスが無ければ FALSE。
///
/// # Errors
///
/// DC でないハンドル。
pub fn flatten_path(state: Altering<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    alter(state, dc, |path| path.finished_mut().map(Path::flatten).is_some())
}

/// `GetPath`: できたパスの点 (論理の座標) と型を書き、点の数を返す。
///
/// `count` が 0 なら数だけを返す。NULL の DC、できたパスが
/// 無い、`count` が点の数より小さい、書けない出力先なら -1 で、どちらの出力先も変えない。x64 は最後のエラーを、できたパスが無ければ
/// `ERROR_CAN_NOT_COMPLETE`、NULL の DC と小さすぎる `count` なら `ERROR_INVALID_PARAMETER` にする。
///
/// # Errors
///
/// DC でないハンドルと、写像を戻せない DC。
pub fn get_path(mut state: Reading<'_>, (dc, points, types, count): (Hdc, Va, Va, DataLength)) -> Result<Answer, Halt> {
    let none = Answer::new(NO_PATH);
    if dc.0 == 0 {
        return Ok(failed(state.bits, WinError::INVALID_PARAMETER, NO_PATH));
    }
    let Some(path) = state.dcs.path(dc).ok_or_else(not_dc)?.finished() else {
        return Ok(failed(state.bits, WinError::CAN_NOT_COMPLETE, NO_PATH));
    };
    let found = path.points();
    let have = u32::clamped(found.len());
    if count.0 == 0 {
        return Ok(Answer::new(have));
    }
    if count.0.cast_signed() < 0 || count.0 < have {
        return Ok(failed(state.bits, WinError::INVALID_PARAMETER, NO_PATH));
    }
    let map = state.dcs.placement(dc).ok_or_else(not_dc)?.map();
    let mut spots = Vec::new();
    for &(at, _) in &found {
        let Point { x, y } = map.fixed_to_logical(at).ok_or(Halt::Refused(Gdi32Case::MappedDrawing.into()))?;
        spots.extend([x, y].into_iter().flat_map(i32::to_le_bytes));
    }
    let kinds: Vec<u8> = found.iter().map(|&(_, kind)| kind).collect();
    let mut before = vec![0; spots.len()];
    if state.guest.read_into(points, &mut before).is_err() || state.guest.write(points, &spots).is_err() {
        return Ok(none);
    }
    if state.guest.write(types, &kinds).is_err() {
        state.guest.write(points, &before)?;
        return Ok(none);
    }
    Ok(Answer::new(have))
}

/// `SetMiterLimit`: 留め継ぎの限りを替え、`old` が NULL でなければ前の限りを書く。1 より小さければ何も変えずに FALSE。`limit` は
/// FLOAT のビット (32 ビットのスタックに積まれる値。x64 は浮動小数点のレジスタで渡すので、この形では呼べない)。
///
/// # Errors
///
/// DC でないハンドル。
pub fn set_miter_limit(mut state: Reading<'_>, (dc, limit, old): (Hdc, Number, Va)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(null_dc());
    }
    let Some(limit) = MiterLimit::of(f32::from_bits(limit.0)) else { return Ok(Answer::new(FALSE)) };
    let attributes = state.dcs.attributes_mut(dc).ok_or_else(not_dc)?;
    let before = attributes.miter().bits();
    attributes.set_miter(limit);
    if old.get() != 0 && state.guest.write(old, &before.to_le_bytes()).is_err() {
        return Ok(Answer::new(FALSE));
    }
    Ok(Answer::new(TRUE))
}

/// `GetMiterLimit`: 留め継ぎの限りを書く。NULL の DC なら FALSE で、x64 は最後のエラーを `ERROR_INVALID_PARAMETER` にする。
///
/// # Errors
///
/// DC でないハンドル。
pub fn get_miter_limit(mut state: Reading<'_>, (dc, out): (Hdc, Va)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(failed(state.bits, WinError::INVALID_PARAMETER, FALSE));
    }
    let limit = state.dcs.attributes(dc).ok_or_else(not_dc)?.miter().bits();
    let written = state.guest.write(out, &limit.to_le_bytes()).is_ok();
    Ok(Answer::new(if written { TRUE } else { FALSE }))
}
