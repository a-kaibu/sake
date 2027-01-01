//! できたパスを領域や輪郭にする関数: `PathToRegion`・`SelectClipPath`・`WidenPath` (guest/pathfill.golden と guest/widenpath.golden)。

#[cfg(test)]
mod tests;

use sake_raster::gdi::map::Tip;
use sake_raster::gdi::path::Path;
use sake_raster::gdi::styled::UserRuns;
use sake_raster::gdi::region::Mode;
use sake_raster::gdi::wide::{Cap, Join, Nib};
use sake_winapi::args::{Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use kome::Resource;

use crate::cases::Gdi32Case;
use crate::clipping::{Table, combine_clip, current, current_mut};
use crate::dc::Hgdi;
use crate::extpen::{PS_GEOMETRIC, PS_NULL};
use crate::ink::Stroke;
use crate::state::DcState;
use crate::stroke::{Shaped, mapped_tip};
use crate::stroke::{geometric_nib, uncut_case};
use crate::surface::Held;

/// FALSE。
const FALSE: u32 = 0;
/// TRUE。
const TRUE: u32 = 1;

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// DC `dc` の記録を終えたパスを取り出す。取り出せば DC にパスは無い。
///
/// NULL の DC なら `ERROR_INVALID_HANDLE`、記録を終えたパスが無ければ最後のエラーを変えずに FALSE の答えを返す。
///
/// # Errors
///
/// NULL でも DC でもないハンドル。
pub fn taken(table: &mut dyn Table, dc: Hdc) -> Result<Result<Path, Answer>, Halt> {
    if dc.0 == 0 {
        return Ok(Err(Answer::fail(WinError::INVALID_HANDLE, FALSE)));
    }
    let held = table.dc_mut(Hgdi(dc.0)).ok_or_else(|| refused(Gdi32Case::NotDc))?;
    Ok(held.path.take().ok_or(Answer::new(FALSE)))
}

/// DC `dc` のパスを取り出した、DC の塗り方の領域。輪郭の無いパスからは領域を作れず、パスが無いときと同じ答え。
fn region(table: &mut dyn Table, dc: Hdc) -> Result<Result<Held, Answer>, Halt> {
    let path = match taken(table, dc)? {
        Ok(path) => path,
        Err(answer) => return Ok(Err(answer)),
    };
    let winding = current(table, dc)?.attributes.polyfill() == 2;
    Ok(path.loops().map(|loops| loops.region(winding)).ok_or(Answer::new(FALSE)))
}

/// `PathToRegion`: パスの輪郭を閉じた中の、装置の座標の領域を作り、パスを捨てる。作れなければ 0。
///
/// # Errors
///
/// NULL でも DC でもないハンドルと、ハンドルの尽き。
pub fn path_to_region(table: &mut dyn Table, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    match region(table, dc)? {
        Ok(made) => {
            let handle = table.add_region(made).ok_or(Halt::Exhausted(Resource::Objects))?;
            Ok(Answer::new(handle.0))
        }
        Err(answer) => Ok(answer),
    }
}

/// `SelectClipPath`: パスの輪郭を閉じた中を、`mode` (`CombineRgn` のモード) で clip と合わせ、パスを捨てる。
///
/// 知らないモードなら、パスも最後のエラーも変えない。
///
/// # Errors
///
/// NULL でも DC でもないハンドルと、画面の DC。
pub fn select_clip_path(table: &mut dyn Table, (dc, mode): (Hdc, Number)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE));
    }
    let Some(mode) = Mode::of(mode.0) else { return Ok(Answer::new(FALSE)) };
    match region(table, dc)? {
        Ok(made) => {
            combine_clip(table, (dc, mode), made)?;
            Ok(Answer::new(TRUE))
        }
        Err(answer) => Ok(answer),
    }
}

/// 選んでいるペンでパスをなぞる先。太さの無い化粧のペンと `PS_NULL` は 1 画素の実線の丸いペン。`ExtCreatePen` の化粧のペンなら `None`。
fn widening_nib(table: &dyn Table, held: &DcState) -> Result<Option<Nib>, Halt> {
    let Some(pen) = table.pen_on(held) else { return Ok(Some(Nib::new(1, Cap::Round, Join::Round))) };
    let shaped = Shaped { style: pen.style, width: pen.width, ext: pen.ext };
    let user = pen.user;
    let stretched_one = shaped.width == 1 && !shaped.ext && held.place().map().shift().is_none();
    if shaped.style & 0xF != PS_NULL && (shaped.width > 1 || shaped.style & PS_GEOMETRIC != 0 || stretched_one) {
        return mapped_nib(held, shaped, user).map(Some);
    }
    Ok(if shaped.ext { None } else { Some(Nib::new(1, Cap::Round, Join::Round)) })
}

/// 太らせるペン `pen` の先を、DC の写像で装置の形にする。
fn mapped_nib(held: &DcState, pen: Shaped, user: UserRuns) -> Result<Nib, Halt> {
    let map = held.place().map();
    let tip = mapped_tip(map, pen);
    if let Some(Tip::Oval(diameter)) = tip {
        return Ok(Nib::oval(diameter));
    }
    let width = if let Some(Tip::Width(pixels)) = tip {
        pixels
    } else if map.shift().is_some() {
        pen.width
    } else {
        return Err(refused(Gdi32Case::MappedDrawing));
    };
    geometric_nib(held, Stroke { style: pen.style, width, user })
}

/// `WidenPath`: できたパスを、選んだペンでなぞった跡の輪郭にする。
///
/// `ExtCreatePen` の化粧のペンか、できたパスが無ければ、最後のエラーもパスも変えずに FALSE。
///
/// # Errors
///
/// DC でないハンドル、測っていないペン、写像で伸びる太いペン、切れない破線。
pub fn widen_path(table: &mut dyn Table, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE));
    }
    let held = current(table, dc)?;
    let Some(path) = held.path.finished() else { return Ok(Answer::new(FALSE)) };
    let Some(nib) = widening_nib(table, held)? else { return Ok(Answer::new(FALSE)) };
    if let Some(why) = path.figures().iter().find_map(|figure| nib.trace(figure).err()) {
        return Err(refused(uncut_case(why)));
    }
    let widened = current_mut(table, Hgdi(dc.0))?.path.finished_mut().is_some_and(|path| path.widen(&nib).is_ok());
    Ok(Answer::new(if widened { TRUE } else { FALSE }))
}
