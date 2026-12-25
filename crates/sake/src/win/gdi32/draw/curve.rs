//! ベジエ曲線: 前進差分 (HFD) による平らな線への分割と PolyBezier。
use crate::guest::Va;
use crate::win::args::{DataLength, Hdc};
use crate::win::division::floor_div;

use sake_raster::gdi::figure::{Figure, Spot, whole};

use super::*;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::dash::Phase;

/// 28.4 固定小数点の化粧線の画素。線が画素の菱形を横切るとき灯し、終点の菱形では灯さない。
/// 並びは `a` から `b` への向き。
pub(super) fn giq_line_spots(a: (i64, i64), b: (i64, i64)) -> Result<Vec<(i64, i64)>, End> {
    let mut spots = giq_crossed(a, b)?;
    let (dx, dy) = (i128::from(b.0).saturating_sub(i128::from(a.0)), i128::from(b.1).saturating_sub(i128::from(a.1)));
    spots.sort_by_key(|&(x, y)| i128::from(x).saturating_mul(dx).saturating_add(i128::from(y).saturating_mul(dy)));
    Ok(spots)
}

/// 28.4 の線が灯す画素を、上の行から左の順に並べたもの。
fn giq_crossed(a: (i64, i64), b: (i64, i64)) -> Result<Vec<(i64, i64)>, End> {
    let (ax, ay, bx, by) = (i128::from(a.0), i128::from(a.1), i128::from(b.0), i128::from(b.1));
    let (dx, dy) = (bx.saturating_sub(ax), by.saturating_sub(ay));
    if dx == 0 && dy == 0 {
        return Ok(Vec::new());
    }
    let px = |v: i128| floor_div(v, 16);
    // 端点の間の画素に前後の余白 (1 と 2) をつけた範囲。
    let span = |a: i128, b: i128| -> Result<(i64, i64), End> {
        let low = px(a.min(b)).checked_sub(1).ok_or(state("線の範囲"))?;
        let high = px(a.max(b)).checked_add(2).ok_or(state("線の範囲"))?;
        Ok((i64::try_from(low).map_err(|_| state("線の範囲"))?, i64::try_from(high).map_err(|_| state("線の範囲"))?))
    };
    let ((x0, x1), (y0, y1)) = (span(ax, bx)?, span(ay, by)?);
    if dx.abs() == dy.abs() && (if dx == dy { ax.saturating_sub(ay) } else { ax.saturating_add(ay) }).rem_euclid(16) == 8 {
        let (lo, hi) = (ax.min(bx), ax.max(bx));
        let mut out = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (cx, cy) = (i128::from(x).saturating_mul(16), i128::from(y).saturating_mul(16));
                let (ex0, ex1) = if dx == dy { (cx.saturating_sub(8), cx) } else { (cx, cx.saturating_add(8)) };
                let edge_x = if dx == dy { cx.saturating_sub(8) } else { cx.saturating_add(8) };
                let on_line = dx.saturating_mul(cy.saturating_sub(ay)) == dy.saturating_mul(edge_x.saturating_sub(ax));
                if on_line && lo.max(ex0) <= hi.min(ex1) && !(ex0..=ex1).contains(&bx) {
                    out.push((x, y));
                }
            }
        }
        return Ok(out);
    }
    let on = |x: i128, y: i128| {
        let (ux, uy) = (x.saturating_sub(ax), y.saturating_sub(ay));
        dx.saturating_mul(uy).saturating_sub(dy.saturating_mul(ux)) == 0 && (0..=dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))).contains(&ux.saturating_mul(dx).saturating_add(uy.saturating_mul(dy)))
    };
    let inside = |p: (i128, i128), c: (i128, i128)| p.0.saturating_sub(c.0).abs().saturating_add(p.1.saturating_sub(c.1).abs()) < 8 || p == (c.0.saturating_add(8), c.1) || p == (c.0, c.1.saturating_add(8));
    let crosses = |c: (i128, i128)| {
        let (ox, oy) = (ax.saturating_sub(c.0), ay.saturating_sub(c.1));
        let mut ts: Vec<(i128, i128)> = vec![(0, 1), (1, 1)];
        if dx != 0 {
            ts.push(if dx > 0 { (ox.saturating_neg(), dx) } else { (ox, dx.saturating_neg()) });
        }
        if dy != 0 {
            ts.push(if dy > 0 { (oy.saturating_neg(), dy) } else { (oy, dy.saturating_neg()) });
        }
        ts.iter().any(|&(n, d)| (0..=d).contains(&n) && (ox.saturating_mul(d).saturating_add(n.saturating_mul(dx))).abs().saturating_add((oy.saturating_mul(d).saturating_add(n.saturating_mul(dy))).abs()) < d.saturating_mul(8)) || on(c.0.saturating_add(8), c.1) || on(c.0, c.1.saturating_add(8))
    };
    let end = (bx, by);
    let column = |at: i128| i64::try_from(px(at)).map_err(|_| state("線の範囲"));
    let mut out = Vec::new();
    for y in y0..=y1 {
        // この行の画素の菱形に届く y の間で、線の通る x の両端。
        let reach = |edge: i128| if dy == 0 { None } else { Some(ax.saturating_add(floor_div(dx.saturating_mul(edge.saturating_sub(ay)).saturating_mul(dy.signum()), dy.abs()))) };
        let middle = i128::from(y).saturating_mul(16);
        let (from, to) = match (reach(middle.saturating_sub(8)), reach(middle.saturating_add(8))) {
            (Some(above), Some(below)) => (column(above.min(below))?.saturating_sub(1).max(x0), column(above.max(below))?.saturating_add(2).min(x1)),
            _ => (x0, x1),
        };
        for x in from..=to {
            let c = (i128::from(x).saturating_mul(16), i128::from(y).saturating_mul(16));
            if crosses(c) && !inside(end, c) {
                out.push((x, y));
            }
        }
    }
    Ok(out)
}

/// GDI の PolyBezier・PolyBezierTo の描画。曲線を分けた折れ線を一つの描画としてなぞる。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Canvas, &Figure, Phase) -> Result<(), End>)]
fn draw_bezier(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas, curve: &Figure, phase: Phase) -> Result<(), End> {
    let Some(pen) = pen_frame(ctx, api, canvas)? else { return Ok(()) };
    stroke(ctx, api, canvas, &pen, phase, &path_spots(&curve.outline())?)
}

/// GDI の PolyBezier: 3 次のベジェ曲線をペンで引く。記録の途中ならパスの新しい図形にする。現在の位置は使わず動かさない。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn poly_bezier(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (Hdc, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "PolyBezier";
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    // 実機は点の数が 3n+1 でなければ FALSE (gdipoly.golden の bez.few・bez.odd と gdipath.golden の few)。
    if count.0 < 4 || count.0.saturating_sub(1) % 3 != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let sink = sink(ctx, API, dc)?;
    let spots: Vec<Spot> = read_points(ctx, API, sink.shift(API)?, points.get(), count.0)?.into_iter().map(whole).collect();
    let curve = Figure::bezier(&spots).ok_or(state("点の列"))?;
    match &sink {
        Sink::Path(tape) => tape.record(ctx, |path| path.add(Some(curve)))?,
        Sink::Canvas(canvas) => draw_bezier(ctx, API, canvas, &curve, Phase::Afresh)?,
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の PolyBezierTo: 現在の位置から 3 次のベジェ曲線をペンで引き (記録の途中ならパスへ足し)、位置は最後の点に移る。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn poly_bezier_to(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (Hdc, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "PolyBezierTo";
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    // 実機は点の数が 3 の倍数でなければ FALSE (gdipoly.golden の bezto.few と gdipath.golden の few)。
    if count.0 < 3 || count.0 % 3 != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let sink = sink(ctx, API, dc)?;
    let read = read_points(ctx, API, sink.shift(API)?, points.get(), count.0)?;
    let from = sink.position(API)?;
    let spots: Vec<Spot> = std::iter::once(from).chain(read.into_iter().map(whole)).collect();
    let curve = Figure::bezier(&spots).ok_or(state("点の列"))?;
    match &sink {
        Sink::Path(tape) => tape.extend(ctx, from, curve.segments)?,
        Sink::Canvas(canvas) => draw_bezier(ctx, API, canvas, &curve, Phase::Onward)?,
    }
    // 位置は最後に使った点の論理の座標 (3 の倍数に満たない端数は使わない)。
    let used = count.0.checked_div(3).unwrap_or(0).saturating_mul(3);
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
