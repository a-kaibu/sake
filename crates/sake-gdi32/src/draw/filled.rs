//! 記録を終えたパスを使う関数: StrokePath・FillPath・StrokeAndFillPath・PathToRegion・SelectClipPath (guest/pathfill.golden)。
//!
//! どれも DC のパスを取り出して使うので、使った後の DC にパスは無い。

use sake_num::{Absent, OrAbsent};
use sake_raster::gdi::figure::Figure;
use sake_raster::gdi::path::{Loops, Path};

use sake_gdi32_core::clipping::combine_clip;
use super::*;
use sake::win::args::{Hdc, Number};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::Gdi;
use sake_gdi32_core::dash::Phase;
use sake_gdi32_core::stroke::Mixing;
use crate::regions::insert_region;

/// DC `dc` の記録を終えたパスを取り出す。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `End`
/// - 後: 取り出せば DC にパスは無い。NULL の DC なら ERROR_INVALID_HANDLE、記録を終えたパスが無ければ最後のエラーを変えずに FALSE の答え @test(sake::guests pathfill::the_default_host_matches_windows)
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
/// - 失敗: 変えうる ctx — 途中まで描いたところで止まる
fn drawn<F: FnOnce(&mut Ctx<'_, '_, Gdi>, &Canvas, &Path) -> Result<(), End>>(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc, draw: F) -> Result<Reply, End> {
    let path = match taken(ctx, api, dc)? {
        Ok(path) => path,
        Err(reply) => return Ok(reply),
    };
    let Sink::Canvas(canvas) = sink(ctx, api, dc)? else { return Err(state("取り出したパスの記録が続いている")) };
    // パスは DC の装置の座標で記録してあるので、描く先の座標にする。
    let path = path.displaced(canvas.target().by);
    draw(ctx, &canvas, &path)?;
    Ok(Reply::Return(TRUE))
}

/// 塗る図形の中の、DC の塗り方の行ごとの区間。
fn loop_rows(target: &Target, loops: &Loops) -> Rows {
    loops.rows(target.dc.attributes.polyfill() == 2, 0..i64::from(target.pixels.layout().height()))
}

/// 塗る図形の中を選んだブラシで塗る。中空のブラシなら塗らない。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Canvas, &Loops) -> Result<(), End>)]
fn fill_loops(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas, loops: &Loops) -> Result<(), End> {
    let target = canvas.target();
    let brush = selected_brush(ctx, &target.dc)?;
    let Some(pat) = pattern(ctx.dll(), brush, target).map_err(|halt| stopped(api, halt))? else { return Ok(()) };
    let rows = loop_rows(target, loops);
    drawing(ctx, api, canvas, |board| board.fill_rows(&rows, &pat, Mixing::Alone))
}

/// 輪郭を選んだペン ([`pen_frame`])。伸縮で太る 1 画素のペンは拒む。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Canvas) -> Result<Option<Tracer>, End>)]
fn path_frame(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas) -> Result<Option<Tracer>, End> {
    let frame = pen_frame(ctx, api, canvas)?;
    if frame.as_ref().is_some_and(|frame| frame.pen.width == 1) && canvas.target().dc.place().map().stretches_across() {
        return Err(unsupported(api, Gdi32Case::MappedDrawing));
    }
    Ok(frame)
}

/// GDI の StrokePath: パスの輪郭をペンでなぞり、パスを捨てる。開いた輪郭の終わりの画素は灯さない。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
pub(crate) fn stroke_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    const API: &str = "StrokePath";
    drawn(ctx, API, dc, |ctx, canvas, path| {
        // 破線の位相は輪郭ごとに 0 から始まり、MoveToEx の後の数え直しの印は残る。
        match path_frame(ctx, API, canvas)? {
            Some(pen) => trace(ctx, API, canvas, &pen, Phase::Framed, path.figures()),
            None => Ok(()),
        }
    })
}

/// GDI の FillPath: パスの輪郭を閉じた中を、DC の塗り方でブラシで塗り、パスを捨てる。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
pub(crate) fn fill_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    const API: &str = "FillPath";
    drawn(ctx, API, dc, |ctx, canvas, path| match path.loops() {
        Some(loops) => fill_loops(ctx, API, canvas, &loops),
        None => Ok(()),
    })
}

/// GDI の StrokeAndFillPath: パスの輪郭を全て閉じて、中を塗ってからなぞり、パスを捨てる。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
pub(crate) fn stroke_and_fill_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    const API: &str = "StrokeAndFillPath";
    drawn(ctx, API, dc, |ctx, canvas, path| {
        let target = canvas.target();
        let rows = path.loops().map(|loops| loop_rows(target, &loops)).absent_default(Absent::Empty);
        let closed: Vec<Figure> = path.figures().iter().map(|figure| Figure { closed: true, ..figure.clone() }).collect();
        let frame = path_frame(ctx, API, canvas)?;
        enclose(ctx, API, canvas, frame.as_ref(), Phase::Framed, &closed, &rows)
    })
}

/// DC `dc` のパスを取り出した、DC の塗り方の領域。輪郭の無いパスからは領域を作れず、[`taken`] のパスが無いときと同じ答え。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hdc) -> Result<Result<Held, Reply>, End>)]
fn region(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc) -> Result<Result<Held, Reply>, End> {
    let path = match taken(ctx, api, dc)? {
        Ok(path) => path,
        Err(reply) => return Ok(Err(reply)),
    };
    let winding = dc_ref_of(ctx.dll(), api, dc.0)?.attributes.polyfill() == 2;
    Ok(path.loops().map(|loops| loops.region(winding)).ok_or(Reply::Return(FALSE)))
}

/// GDI の PathToRegion: パスの輪郭を閉じた中の、装置の座標の領域を作り、パスを捨てる。作れなければ 0。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
pub(crate) fn path_to_region(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    const API: &str = "PathToRegion";
    Ok(match region(ctx, API, dc)? {
        Ok(region) => Reply::Return(insert_region(ctx, API, region)?),
        Err(reply) => reply,
    })
}

/// GDI の SelectClipPath: パスの輪郭を閉じた中を、`mode` (CombineRgn のモード) で clip と合わせ、パスを捨てる。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number)) -> Result<Reply, End>)]
pub(crate) fn select_clip_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc, mode): (Hdc, Number)) -> Result<Reply, End> {
    const API: &str = "SelectClipPath";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    // 知らないモードなら、パスも最後のエラーも変えない。
    let Some(mode) = Mode::of(mode.0) else { return Ok(Reply::Return(FALSE)) };
    match region(ctx, API, dc)? {
        Ok(region) => {
            combine_clip(ctx.dll_mut(), (dc, mode), region).map_err(|halt| stopped(API, halt))?;
            Ok(Reply::Return(TRUE))
        }
        Err(reply) => Ok(reply),
    }
}
