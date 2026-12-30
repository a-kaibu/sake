//! 終えていない描画のバッファに、DC・写す先・四角・画素の番地を問う関数と、画素を直に変える関数。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::geom::Point;
use sake_winapi::args::{Alpha, PaintBuffer};
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::calls::{E_FAIL, E_INVALIDARG, E_POINTER, Paints, S_OK, answer_at, cleared, rect_at};
use super::paints::Surface;
use super::{Change, turned};
use crate::cases::UxthemeCase;

/// `GetBufferedPaintDC(paint)`。
///
/// # Errors
///
/// 知らないハンドル。
pub fn get_dc<S: Surface>(view: Paints<'_, S>, (paint,): (PaintBuffer,)) -> Result<Answer, Halt> {
    view.themes.called();
    let dc = view.buffered.paint(paint.0)?.map(|paint| paint.surface.dc()).absent(Absent::NotFound, 0);
    Ok(cleared(dc))
}

/// `GetBufferedPaintTargetDC(paint)`。
///
/// # Errors
///
/// 知らないハンドル。
pub fn get_target_dc<S>(view: Paints<'_, S>, (paint,): (PaintBuffer,)) -> Result<Answer, Halt> {
    view.themes.called();
    let dc = view.buffered.paint(paint.0)?.map(|paint| paint.target).absent(Absent::NotFound, 0);
    Ok(cleared(dc))
}

/// `GetBufferedPaintTargetRect(paint, rect)`。`rect` が NULL なら最後のエラーを変えずに E_POINTER。
///
/// # Errors
///
/// 知らないハンドルと書けない `rect`。
pub fn get_target_rect<S>(mut view: Paints<'_, S>, (paint, rect): (PaintBuffer, Va)) -> Result<Answer, Halt> {
    view.themes.called();
    if rect.get() == 0 {
        return Ok(Answer::new(E_POINTER));
    }
    let Some(area) = view.buffered.paint(paint.0)?.map(|paint| paint.area) else {
        return Ok(cleared(E_FAIL));
    };
    answer_at(&mut view.guest, rect, &area.bytes())?;
    Ok(cleared(S_OK))
}

/// `GetBufferedPaintBits(paint, bits, row)`。ポインタが NULL なら最後のエラーを変えずに E_POINTER。BPBF_COMPATIBLEBITMAP は NULL と 0 を書いて E_FAIL。
///
/// # Errors
///
/// 知らないハンドルと書けないポインタ。
pub fn get_bits<S: Surface>(mut view: Paints<'_, S>, (paint, bits, row): (PaintBuffer, WordOut, Va)) -> Result<Answer, Halt> {
    view.themes.called();
    if bits.at().get() == 0 || row.get() == 0 {
        return Ok(Answer::new(E_POINTER));
    }
    let Some(paint) = view.buffered.paint(paint.0)? else {
        return Ok(cleared(E_FAIL));
    };
    let (start, width, result) = if paint.form.lends_bits() { (paint.surface.bits().get(), paint.surface.layout().width(), S_OK) } else { (0, 0, E_FAIL) };
    answer_at(&mut view.guest, bits.at(), &bits.encoded(start))?;
    answer_at(&mut view.guest, row, &width.to_le_bytes())?;
    Ok(cleared(result))
}

/// 画素の一部を変える。
fn repaint<S: Surface>(mut view: Paints<'_, S>, paint: u32, rect: u32, change: Change) -> Result<Answer, Halt> {
    const OUTSIDE: Halt = Halt::Broken(sake_core::end::Broken::State("描画のバッファの画素の帯"));
    view.themes.called();
    let area = rect_at(&mut view.guest, rect)?;
    let Some(paint) = view.buffered.paint(paint)? else {
        return Ok(cleared(E_FAIL));
    };
    if area.is_some_and(turned) {
        return Ok(cleared(E_INVALIDARG));
    }
    if !change.fits(paint.form) {
        return Ok(cleared(E_FAIL));
    }
    let Some(part) = paint.part(area) else {
        return Ok(cleared(S_OK));
    };
    let (start, layout) = (paint.surface.bits(), paint.surface.layout());
    for y in part.top..part.bottom {
        let band = layout.span(y, part.left..part.right).ok_or(OUTSIDE)?;
        let at = Va::new(band.address(start.get()).ok_or(OUTSIDE)?);
        let len = usize::try_from(band.len).map_err(|_| OUTSIDE)?;
        let mut bytes = refuse_fault(view.guest.read_vec(at, len), UxthemeCase::UnwritablePaintAnswer)?;
        for x in part.left..part.right {
            let raw = band.get(&bytes, Point { x, y }).ok_or(OUTSIDE)?;
            band.put(&mut bytes, Point { x, y }, change.raw(raw)).ok_or(OUTSIDE)?;
        }
        answer_at(&mut view.guest, at, &bytes)?;
    }
    Ok(cleared(S_OK))
}

/// `BufferedPaintClear(paint, rect)`。
///
/// # Errors
///
/// 知らないハンドルと読めない `rect`、読み書きできない画素。
pub fn clear<S: Surface>(view: Paints<'_, S>, (paint, rect): (PaintBuffer, Va)) -> Result<Answer, Halt> {
    repaint(view, paint.0, rect.get(), Change::Erase)
}

/// `BufferedPaintSetAlpha(paint, rect, alpha)`。
///
/// # Errors
///
/// 知らないハンドルと読めない `rect`、読み書きできない画素。
pub fn set_alpha<S: Surface>(view: Paints<'_, S>, (paint, rect, alpha): (PaintBuffer, Va, Alpha)) -> Result<Answer, Halt> {
    let [alpha, _, _, _] = alpha.0.to_le_bytes();
    repaint(view, paint.0, rect.get(), Change::Alpha(alpha))
}
