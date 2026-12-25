//! ベジエ曲線: 前進差分 (HFD) による平らな線への分割と PolyBezier。
use crate::guest::Va;
use crate::win::args::{DataLength, Hdc};
use crate::win::division::floor_div;

use crate::win::cases::Gdi32Case;
use super::*;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// 28.4 固定小数点の化粧線の画素。線が画素の菱形を横切るとき灯し、終点の菱形では灯さない。
pub(super) fn giq_line_spots(a: (i64, i64), b: (i64, i64)) -> Result<Vec<(i64, i64)>, End> {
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
    let mut out = Vec::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            let c = (i128::from(x).saturating_mul(16), i128::from(y).saturating_mul(16));
            if crosses(c) && !inside(end, c) {
                out.push((x, y));
            }
        }
    }
    Ok(out)
}

/// GDI の PolyBezier・PolyBezierTo の共通部。3 点ごとに区間を進め、分けた折れ線で結ぶ。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, &[(i64, i64)], bool) -> Result<(), End>)]
pub(super) fn draw_bezier(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, spots: &[(i64, i64)], use_position: bool) -> Result<(), End> {
    let pen = pen_draw(ctx, api, target)?;
    let mut iter = spots.iter();
    let mut cur = if use_position {
        let start = target.dc.attributes.position;
        let (sx, sy) = target.dc.shift(api)?.point(start[0], start[1]);
        (sx, sy)
    } else {
        *iter.next().ok_or(state("点の列"))?
    };
    if pen.width > 1 {
        return Err(unsupported(api, Gdi32Case::WidePen));
    }
    if pen.style & 0x0001_0000 != 0 {
        return Err(unsupported(api, Gdi32Case::GeometricPen));
    }
    if !matches!(pen.style, 0 | 5 | 6) {
        return Err(unsupported(api, Gdi32Case::DashedPen));
    }
    while let (Some(&c1), Some(&c2), Some(&end)) = (iter.next(), iter.next(), iter.next()) {
        let mut q = [cur, c1, c2, end];
        for spot in &mut q {
            spot.0 = spot.0.checked_mul(16).ok_or(state("ベジェの座標"))?;
            spot.1 = spot.1.checked_mul(16).ok_or(state("ベジェの座標"))?;
        }
        let flattened = bezier::flatten(q);
        let mut prev = q[0];
        for next in flattened {
            for (x, y) in giq_line_spots(prev, next)? {
                if pen.style != 5 {
                    paint_pixel(ctx, target, x, y, pen.color)?;
                }
            }
            prev = next;
        }
        cur = end;
    }
    Ok(())
}

/// GDI の PolyBezier: 3 次のベジェ曲線をペンで引く。現在の位置は使わず動かさない。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn poly_bezier(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (Hdc, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "PolyBezier";
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    // 実機は点の数が 3n+1 でなければ FALSE (gdipoly.golden の bez.few・bez.odd)。
    if count.0 < 4 || count.0.saturating_sub(1) % 3 != 0 {
        return Ok(Reply::Return(FALSE));
    }
    let target = draw_target(ctx, API, dc.0)?;
    let spots = read_points(ctx, API, &target, points.get(), count.0)?;
    draw_bezier(ctx, API, &target, &spots, false)?;
    Ok(Reply::Return(TRUE))
}

/// GDI の PolyBezierTo: 現在の位置から 3 次のベジェ曲線をペンで引き、位置は最後の点に移る。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn poly_bezier_to(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (Hdc, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "PolyBezierTo";
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    // 実機は点の数が 3 の倍数でなければ FALSE (gdipoly.golden の bezto.few)。
    if count.0 < 3 || count.0 % 3 != 0 {
        return Ok(Reply::Return(FALSE));
    }
    let target = draw_target(ctx, API, dc.0)?;
    let spots = read_points(ctx, API, &target, points.get(), count.0)?;
    draw_bezier(ctx, API, &target, &spots, true)?;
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
    current.attributes.position = logical;
    Ok(())
}
