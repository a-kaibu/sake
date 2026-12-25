//! 記録を終えたパスを使う関数: StrokePath・FillPath・StrokeAndFillPath・PathToRegion・SelectClipPath (guest/pathfill.golden)。
//!
//! どれも DC のパスを取り出して使うので、使った後の DC にパスは無い。

use sake_raster::gdi::figure::Figure;
use sake_raster::gdi::path::{Loops, Path};

use super::clip::combine_clip;
use super::*;
use crate::win::args::{Hdc, Number};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::dash::Phase;
use crate::win::gdi32::regions::insert_region;

/// DC `dc` の記録を終えたパスを取り出す。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `End`
/// - 後: 取り出せば DC にパスは無い。NULL の DC なら ERROR_INVALID_HANDLE、記録を終えたパスが無ければ最後のエラーを変えずに FALSE の答え @test(sake::guests pathfill::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hdc) -> Result<Result<Path, Reply>, End>)]
fn taken(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc) -> Result<Result<Path, Reply>, End> {
    if dc.0 == 0 {
        return Ok(Err(ctx.fail(WinError::INVALID_HANDLE, FALSE)?));
    }
    let current = ctx.dll_mut().dc_state_mut(Hgdi(dc.0)).ok_or(unsupported(api, Gdi32Case::NotDc))?;
    Ok(current.path.take().ok_or(Reply::Return(FALSE)))
}

/// DC `dc` のパスを取り出して、描ける面に `draw` で描く。
///
/// # 契約
/// - 拒む: [`taken`] と `sink` の拒むもの、`draw` の `End`
/// - 後: 描いて TRUE。取り出せなければ [`taken`] の答え @test(sake::guests pathfill::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで描いたところで止まる
fn drawn<F: FnOnce(&mut Ctx<'_, '_, Gdi>, &Canvas, &Path) -> Result<(), End>>(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc, draw: F) -> Result<Reply, End> {
    let path = match taken(ctx, api, dc)? {
        Ok(path) => path,
        Err(reply) => return Ok(reply),
    };
    let Sink::Canvas(canvas) = sink(ctx, api, dc)? else { return Err(state("取り出したパスの記録が続いている")) };
    draw(ctx, &canvas, &path)?;
    Ok(Reply::Return(TRUE))
}

/// 塗る図形の中を選んだブラシで塗る。中空のブラシなら塗らない。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, &Loops) -> Result<(), End>)]
fn fill_loops(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, loops: &Loops) -> Result<(), End> {
    let brush = selected_brush(ctx, &target.dc)?;
    let Some(pat) = pattern(ctx.dll(), api, brush, target)? else { return Ok(()) };
    let rows = loops.rows(target.dc.attributes.polyfill == 2, 0..i64::from(target.pixels.layout().height()));
    fill_fixed_rows_pattern(ctx, target, &rows, &pat)
}

/// 輪郭を選んだペンでなぞる。破線の位相は輪郭ごとに 0 から始まり、MoveToEx の後の数え直しの印は残る。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Canvas, &[Figure]) -> Result<(), End>)]
fn trace_path(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas, figures: &[Figure]) -> Result<(), End> {
    let Some(pen) = pen_frame(ctx, api, canvas)? else { return Ok(()) };
    if pen.pen.width == 1 && canvas.target().dc.place().map().stretches_across() {
        return Err(unsupported(api, Gdi32Case::MappedDrawing));
    }
    trace(ctx, api, canvas, &pen, Phase::Framed, figures)
}

/// GDI の StrokePath: パスの輪郭をペンでなぞり、パスを捨てる。開いた輪郭の終わりの画素は灯さない。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn stroke_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    const API: &str = "StrokePath";
    drawn(ctx, API, dc, |ctx, canvas, path| trace_path(ctx, API, canvas, path.figures()))
}

/// GDI の FillPath: パスの輪郭を閉じた中を、DC の塗り方でブラシで塗り、パスを捨てる。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn fill_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    const API: &str = "FillPath";
    drawn(ctx, API, dc, |ctx, canvas, path| path.loops().map_or(Ok(()), |loops| fill_loops(ctx, API, canvas.target(), &loops)))
}

/// GDI の StrokeAndFillPath: パスの輪郭を全て閉じて、中を塗ってからなぞり、パスを捨てる。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn stroke_and_fill_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    const API: &str = "StrokeAndFillPath";
    drawn(ctx, API, dc, |ctx, canvas, path| {
        if let Some(loops) = path.loops() {
            fill_loops(ctx, API, canvas.target(), &loops)?;
        }
        let closed: Vec<Figure> = path.figures().iter().map(|figure| Figure { closed: true, ..figure.clone() }).collect();
        trace_path(ctx, API, canvas, &closed)
    })
}

/// DC `dc` のパスを取り出した、DC の塗り方の領域。輪郭の無いパスからは領域を作れず、[`taken`] のパスが無いときと同じ答え。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hdc) -> Result<Result<Held, Reply>, End>)]
fn region(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc) -> Result<Result<Held, Reply>, End> {
    let path = match taken(ctx, api, dc)? {
        Ok(path) => path,
        Err(reply) => return Ok(Err(reply)),
    };
    let winding = dc_ref_of(ctx.dll(), api, dc.0)?.attributes.polyfill == 2;
    Ok(path.loops().map(|loops| loops.region(winding)).ok_or(Reply::Return(FALSE)))
}

/// GDI の PathToRegion: パスの輪郭を閉じた中の、装置の座標の領域を作り、パスを捨てる。作れなければ 0。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn path_to_region(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    const API: &str = "PathToRegion";
    Ok(match region(ctx, API, dc)? {
        Ok(region) => Reply::Return(insert_region(ctx, API, region)?),
        Err(reply) => reply,
    })
}

/// GDI の SelectClipPath: パスの輪郭を閉じた中を、`mode` (CombineRgn のモード) で clip と合わせ、パスを捨てる。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn select_clip_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc, mode): (Hdc, Number)) -> Result<Reply, End> {
    const API: &str = "SelectClipPath";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    // 知らないモードなら、パスも最後のエラーも変えない。
    let Some(mode) = Mode::of(mode.0) else { return Ok(Reply::Return(FALSE)) };
    match region(ctx, API, dc)? {
        Ok(region) => {
            combine_clip(ctx, API, dc.0, region, mode)?;
            Ok(Reply::Return(TRUE))
        }
        Err(reply) => Ok(reply),
    }
}
