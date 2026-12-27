//! ベジエ曲線: 前進差分 (HFD) による平らな線への分割と PolyBezier。
use sake::guest::Va;
use sake::win::args::{DataLength, Hdc};

use sake_raster::gdi::figure::{Figure, Spot};

use super::*;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::Gdi;
use sake_gdi32_core::dash::Phase;

/// GDI の PolyBezier・PolyBezierTo の描画。曲線を分けた折れ線を一つの描画としてなぞる。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Canvas, &Figure, Phase) -> Result<(), End>)]
fn draw_bezier(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas, curve: &Figure, phase: Phase) -> Result<(), End> {
    let Some(pen) = pen_frame(ctx, api, canvas)? else { return Ok(()) };
    trace(ctx, api, canvas, &pen, phase, std::slice::from_ref(curve))
}

/// GDI の PolyBezier: 3 次のベジェ曲線をペンで引く。記録の途中ならパスの新しい図形にする。現在の位置は使わず動かさない。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength)) -> Result<Reply, End>)]
pub(crate) fn poly_bezier(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (Hdc, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "PolyBezier";
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    // 実機は点の数が 3n+1 でなければ FALSE (gdipoly.golden の bez.few・bez.odd と gdipath.golden の few)。
    if count.0 < 4 || count.0.saturating_sub(1) % 3 != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let sink = sink(ctx, API, dc)?;
    let spots: Vec<Spot> = read_points(ctx, API, &sink.plane(API)?, points.get(), count.0)?;
    let curve = Figure::bezier(&spots).ok_or(state("点の列"))?;
    match &sink {
        Sink::Path(tape) => tape.record(ctx, |path| path.add(Some(curve)))?,
        Sink::Canvas(canvas) => draw_bezier(ctx, API, canvas, &curve, Phase::Afresh)?,
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の PolyBezierTo: 現在の位置から 3 次のベジェ曲線をペンで引き (記録の途中ならパスへ足し)、位置は最後の点に移る。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength)) -> Result<Reply, End>)]
pub(crate) fn poly_bezier_to(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (Hdc, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "PolyBezierTo";
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    // 実機は点の数が 3 の倍数でなければ FALSE (gdipoly.golden の bezto.few と gdipath.golden の few)。
    if count.0 < 3 || count.0 % 3 != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let sink = sink(ctx, API, dc)?;
    let read = read_points(ctx, API, &sink.plane(API)?, points.get(), count.0)?;
    let from = sink.position(API)?;
    let spots: Vec<Spot> = std::iter::once(from).chain(read).collect();
    let curve = Figure::bezier(&spots).ok_or(state("点の列"))?;
    match &sink {
        Sink::Path(tape) => tape.extend(ctx, from, curve.segments)?,
        Sink::Canvas(canvas) => draw_bezier(ctx, API, canvas, &curve, Phase::Onward)?,
    }
    // 位置は最後に使った点の論理の座標 (3 の倍数に満たない端数は使わない)。
    let used = (count.0 / 3).saturating_mul(3);
    let last_index = used.checked_sub(1).ok_or(state("点の列"))?;
    set_position_to_point(ctx, API, dc.0, points.get(), last_index)?;
    Ok(Reply::Return(TRUE))
}

/// 点の列の `index` 番目を読んで現在の位置にする (論理の座標)。
///
/// # 契約
/// - 前: `points` に `index` 番目の点がある
/// - 拒む: 読めない点なら `End`
/// - 後: 位置はその点の論理の座標 @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点を読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32, u32) -> Result<(), End>)]
pub(super) fn set_position_to_point(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, points: u32, index: u32) -> Result<(), End> {
    let logical = read_logical_point(ctx, api, points, index)?;
    let current = ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    current.place.reach(logical);
    Ok(())
}
