//! 終えていないバッファに、DC・写す先・四角・画素の番地を問う関数。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::PaintBuffer;
use sake::win::ctx::Ctx;
use sake_num::{Absent, OrAbsent as _};

use super::{E_FAIL, E_POINTER, S_OK, answer_at, called, cleared, paint};
use crate::uxtheme::Uxtheme;

/// この組の関数の表。
pub(in crate::uxtheme) static APIS: [Api; 4] = [
    api!(Uxtheme, "GetBufferedPaintDC", get_buffered_paint_dc),
    api!(Uxtheme, "GetBufferedPaintTargetDC", get_buffered_paint_target_dc),
    api!(Uxtheme, "GetBufferedPaintTargetRect", get_buffered_paint_target_rect),
    api!(Uxtheme, "GetBufferedPaintBits", get_buffered_paint_bits),
];

/// `GetBufferedPaintDC(paint)`。
///
/// # 契約
/// - 拒む: 知らないハンドルは `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: バッファの DC、NULL なら 0。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (PaintBuffer,)) -> Result<Reply, End>)]
fn get_buffered_paint_dc(ctx: &mut Ctx<'_, '_, Uxtheme>, (handle,): (PaintBuffer,)) -> Result<Reply, End> {
    called(ctx);
    let dc = paint(ctx, "GetBufferedPaintDC", handle.0)?.map(|paint| paint.buffer.dc()).absent(Absent::NotFound, 0);
    cleared(ctx, dc)
}

/// `GetBufferedPaintTargetDC(paint)`。
///
/// # 契約
/// - 拒む: 知らないハンドルは `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: 写す先の DC、NULL なら 0。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (PaintBuffer,)) -> Result<Reply, End>)]
fn get_buffered_paint_target_dc(ctx: &mut Ctx<'_, '_, Uxtheme>, (handle,): (PaintBuffer,)) -> Result<Reply, End> {
    called(ctx);
    let dc = paint(ctx, "GetBufferedPaintTargetDC", handle.0)?.map(|paint| paint.target).absent(Absent::NotFound, 0);
    cleared(ctx, dc)
}

/// `GetBufferedPaintTargetRect(paint, rect)`。
///
/// # 契約
/// - 拒む: 知らないハンドルと書けない `rect` は `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: `rect` が NULL なら最後のエラーを変えずに E_POINTER。ハンドルが NULL なら書かずに E_FAIL。他は始めたときの四角を書いて S_OK。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (PaintBuffer, Va)) -> Result<Reply, End>)]
fn get_buffered_paint_target_rect(ctx: &mut Ctx<'_, '_, Uxtheme>, (handle, rect): (PaintBuffer, Va)) -> Result<Reply, End> {
    const API: &str = "GetBufferedPaintTargetRect";
    called(ctx);
    if rect.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let Some(area) = paint(ctx, API, handle.0)?.map(|paint| paint.area) else {
        return cleared(ctx, E_FAIL);
    };
    answer_at(ctx, API, rect.get(), &area.bytes())?;
    cleared(ctx, S_OK)
}

/// `GetBufferedPaintBits(paint, bits, row)`。
///
/// # 契約
/// - 拒む: 知らないハンドルと書けないポインタは `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: ポインタが NULL なら最後のエラーを変えずに E_POINTER。ハンドルが NULL なら書かずに E_FAIL。BPBF_COMPATIBLEBITMAP なら NULL と 0 を書いて E_FAIL。他は画素の番地と一行の画素の数を書いて S_OK。最後のエラーは 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (PaintBuffer, Va, Va)) -> Result<Reply, End>)]
fn get_buffered_paint_bits(ctx: &mut Ctx<'_, '_, Uxtheme>, (handle, bits, row): (PaintBuffer, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetBufferedPaintBits";
    called(ctx);
    if bits.get() == 0 || row.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let Some(paint) = paint(ctx, API, handle.0)? else {
        return cleared(ctx, E_FAIL);
    };
    let (start, width, result) = if paint.form.lends_bits() { (paint.buffer.bits().get(), paint.buffer.layout().width(), S_OK) } else { (0, 0, E_FAIL) };
    answer_at(ctx, API, bits.get(), &start.to_le_bytes())?;
    answer_at(ctx, API, row.get(), &width.to_le_bytes())?;
    cleared(ctx, result)
}
