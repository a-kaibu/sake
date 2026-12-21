//! 図形の記録 — 楕円・円弧・矩形・丸い矩形・AngleArc を win32k の構築でベジェに展開する。

use sake_cpu::integer::{f32_from_f64, f64_from_i64, low_i32, trunc_i32_from_f64, trunc_i64_from_f64};

use super::{ccw, ceil16, device_box, line_to_point, push, sat_i32, scale_factor, transform, transform_input};
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::path::{PT_BEZIERTO, PT_CLOSEFIGURE, PT_LINETO, PT_MOVETO};

/// 円弧の図形の引数 — 箱と半径方向の2点と種類。
pub(crate) struct ArcShape {
    /// 箱 (左・上・右・下)。
    pub bx: (i32, i32, i32, i32),
    /// 始点の方向。
    pub start: (i32, i32),
    /// 終点の方向。
    pub end: (i32, i32),
    /// 種類 — 0 は弧・1 は弓形・2 は扇・3 は ArcTo。
    pub kind: u32,
}

/// 度の三角関数 — 90 の倍数では正確な値に吸着する。浮動小数点の cos(270°) は 0 でなく微小な負で、
/// 中心の .5 の丸めが上下で割れるのを防ぐ (gdipath.golden rec.ellipse.9 — 下端も上端も x は 7)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: (sin, cos) — deg が 90 の倍数なら正確な値
#[flux_rs::spec(fn(f64) -> (f64, f64))]
pub(crate) fn qtrig(deg: f64) -> (f64, f64) {
    if deg % 90.0 == 0.0 {
        let q = (deg / 90.0).rem_euclid(4.0);
        if q == 0.0 {
            return (0.0, 1.0);
        }
        if q == 1.0 {
            return (1.0, 0.0);
        }
        if q == 2.0 {
            return (0.0, -1.0);
        }
        return (-1.0, 0.0);
    }
    let rad = deg * (std::f64::consts::PI / 180.0);
    (rad.sin(), rad.cos())
}
/// AngleArc の記録 — 今の位置から円弧の始点への線と、円弧のベジェ (kikizake path anglearc)。
/// 半径は円なので楕円の箱の規約は関係ない。角度は度で掃引の正は反時計回り (y 下向き)。
///
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: 失敗しない
/// - 後: 今の位置から円弧の始点への線と円弧のベジェを足す。パスが空なら今の位置の moveto が先
/// - 変える: ctx
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, f64, f64, f64, f64, f64) -> Option<(i32, i32)>)]
pub(crate) fn record_angle_arc(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, cx: f64, cy: f64, radius: f64, start_deg: f64, sweep_deg: f64) -> Option<(i32, i32)> {
    // 中心は入力の点 — 整数の装置に。半径は長さなので倍率で伸ばす (近似 — 異方性は深井戸)
    let (dcx, dcy) = {
        let (tx, ty) = transform(ctx, dc, cx, cy);
        (sat_i32(tx), sat_i32(ty))
    };
    let (sx_scale, _) = scale_factor(ctx, dc);
    let dradius = radius * sx_scale;
    // win32kfull の AngleArc の構築 (kikizake のモデル) — 28.4 固定小数点で、表の三角と
    // 往復の回転。範囲外なら None で何も記録しない
    let ix = trunc_i32_from_f64(dcx);
    let iy = trunc_i32_from_f64(dcy);
    let iradius = u32::try_from(trunc_i64_from_f64(dradius)).ok()?;
    let built = crate::win::gdi32::arc::anglearc_beziers(ix, iy, iradius, f32_from_f64(start_deg), f32_from_f64(sweep_deg));
    let empty = ctx.dll().dc_ref(Hgdi(dc)).is_none_or(|state| state.path.as_ref().is_none_or(|path| path.points.is_empty()));
    if empty {
        // 今の位置は論理の整数 — 入力の点として装置に変換する
        let (px, py) = ctx.dll().dc_ref(Hgdi(dc)).map_or((0, 0), |state| (state.attributes.position[0], state.attributes.position[1]));
        let (tx, ty) = transform_input(ctx, dc, px, py);
        push(ctx, dc, tx, ty, PT_MOVETO);
    }
    let (start, beziers) = built?;
    // 28.4 の点は 16 で割ると f64 に正確に乗る (2^-4 の倍数)
    let fx = |p: (i64, i64)| (f64_from_i64(p.0) / 16.0, f64_from_i64(p.1) / 16.0);
    let (sx, sy) = fx(start);
    line_to_point(ctx, dc, sx, sy);
    let mut last = start;
    for g in &beziers {
        for &q in g {
            let (qx, qy) = fx(q);
            push(ctx, dc, qx, qy, PT_BEZIERTO);
            last = q;
        }
    }
    // 位置は最後の点の床 (28.4 の算術シフト — kikizake path anglearc 系列)
    Some((low_i32(last.0 >> 4), low_i32(last.1 >> 4)))
}

/// 楕円の記録 — moveto + 4 ベジェ (最後は close)。始点は右。
/// win32k の EBOX の構築の厳密な移植 (逆アセンブルと実機プローブで確定):
/// 変換した箱の 3 角から基底ベクトルを差分で作り、(v+1)>>1 で半減し、
/// 制御点の遠さは 64 ビットの床の乗算。全て 28.4 固定小数点の整数の算術。
///
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: 失敗しない
/// - 後: 楕円の moveto と 4 ベジェを足す (最後は閉じる印つき)。始点は右で向きは ArcDirection
/// - 変える: ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, i32, i32, i32, i32))]
pub(crate) fn record_ellipse(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, left: i32, top: i32, right: i32, bottom: i32) {
    // 箱は入力の点 — 変換して整数の装置に丸めてから、装置の空間で生成する
    // (実機プローブ: 16 対 1 で ±1280 の箱は装置 ±80 の整数になり、中心は装置の -0.5 —
    // 論理で生成して変換すると中心は -0.5/16 になり合わない)
    let (dl, dt, dr, db) = device_box(ctx, dc, left, top, right, bottom);
    if dr <= dl || db <= dt {
        // 空の箱は何も記録しない (kikizake path arcfix-0: 幅 0 の ellipse は path 0)
        return;
    }
    // win32k の構築は 32 ビットの折り返し算術 — 幅が 2^31 に触れる箱は図を持たない
    // (kikizake path ellipsebig/edge/wrap — kikizake のモデルそのまま)
    let (il, it, ir, ib) = (trunc_i32_from_f64(dl), trunc_i32_from_f64(dt), trunc_i32_from_f64(dr), trunc_i32_from_f64(db));
    let cw = !ccw(ctx, dc);
    let Some(chain) = crate::win::gdi32::arc::ellipse_points_model(il, it, ir, ib, cw) else {
        return;
    };
    let unfix = |p: (i64, i64)| (f64::from(sake_cpu::integer::low_i32(p.0)) / 16.0, f64::from(sake_cpu::integer::low_i32(p.1)) / 16.0);
    let widened: Vec<(i64, i64)> = chain.iter().map(|&(x, y)| (i64::from(x), i64::from(y))).collect();
    let pts: Vec<((i64, i64), u8)> = widened.iter().skip(1).map(|&q| (q, PT_BEZIERTO)).collect();
    emit_figure(ctx, dc, widened.first().copied().unwrap_or((0, 0)), &pts, &unfix);
}

/// 矩形の記録 — 4 点。[l,r) 規約。向きで始点と回り方が変わる (kikizake path shape-2)。
///
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: 失敗しない
/// - 後: 矩形の 4 点を足す。逆転は正規化し、向きで始点と回り方が変わる
/// - 変える: ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, i32, i32, i32, i32))]
pub(crate) fn record_rectangle(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, left: i32, top: i32, right: i32, bottom: i32) {
    // 逆転は device_box が正規化する (kikizake path shape-3 — 逆転した矩形は正規と同じ記録)
    // 箱は入力の点 — 整数の装置に丸めてから [l,r) の 1 は装置の単位で引く (楕円の中心の証拠と同じ)
    let (dl, dt, dr, db) = device_box(ctx, dc, left, top, right, bottom);
    let (r, b) = (dr - 1.0, db - 1.0);
    let counterclockwise = ccw(ctx, dc);
    // 反時計回り: 右上→左上→左下→右下。時計回り: 右下→左下→左上→右上
    let corners = if counterclockwise { [(r, dt), (dl, dt), (dl, b), (r, b)] } else { [(r, b), (dl, b), (dl, dt), (r, dt)] };
    for (i, (x, y)) in corners.iter().enumerate() {
        let kind = if i == 0 { PT_MOVETO } else if i == 3 { PT_LINETO | PT_CLOSEFIGURE } else { PT_LINETO };
        push(ctx, dc, ceil16(*x), ceil16(*y), kind);
    }
}

/// 丸い矩形の記録 — win32k の整数規則 (arc.rs) の構築をそのまま使う。
///
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: 失敗しない
/// - 後: 丸い矩形の輪郭を足す。幅か高さがちょうど 0 の箱は何も記録しない (arcpath-85・curve-158)
/// - 変える: ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, (i32, i32, i32, i32), i32, i32))]
pub(crate) fn record_round_rect(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, box_: (i32, i32, i32, i32), width: i32, height: i32) {
    let (left, top, right, bottom) = box_;
    use crate::win::gdi32::arc::{RoundRectSeg, roundrect_controls_dir};
    let counterclockwise = ccw(ctx, dc);
    // 箱の入力の点は整数の装置に丸める — 角の構築は win32k の整数規則 (arc.rs) をそのまま使う
    let (dl, dt, dr, db) = device_box(ctx, dc, left, top, right, bottom);
    let as_i64 = |v: f64| crate::win::gdi32::xform::round_half_up(v - 0.5);
    let (il, it, ir, ib) = (as_i64(dl), as_i64(dt), as_i64(dr), as_i64(db));
    // 幅か高さがちょうど 0 の箱は何も記録しない (arcpath-85・curve-158 — ±1 や逆転は構築する)
    if ir.wrapping_sub(il) == 0 || ib.wrapping_sub(it) == 0 {
        return;
    }
    let (start, segments) = roundrect_controls_dir(il, it, ir, ib, (width, height), !counterclockwise);
    // 28.4 固定小数点を連続の装置の座標に戻す (16 で割るだけ — 値は正確)
    let px = |p: (i64, i64)| (f64_from_i64(p.0) / 16.0, f64_from_i64(p.1) / 16.0);
    // 区間の列を点の列にほぐす: (点, 種類) — ベジェは 3 点ずつ
    let mut chain: Vec<((i64, i64), u8)> = Vec::new();
    let mut junctions: Vec<(i64, i64)> = vec![start];
    for segment in &segments {
        match segment {
            RoundRectSeg::Bezier(q) => {
                chain.push((q[0], PT_BEZIERTO));
                chain.push((q[1], PT_BEZIERTO));
                chain.push((q[2], PT_BEZIERTO));
                junctions.push(q[2]);
            }
            RoundRectSeg::Line(end) => {
                chain.push((*end, PT_LINETO));
                junctions.push(*end);
            }
        }
    }
    if counterclockwise {
        emit_figure(ctx, dc, start, &chain, &px);
    } else {
        // 時計回りは反時計回りの輪郭を厳密に逆順にたどる (kikizake path rrgrid-100:
        // 始点は反時計回りの最後の角の終わり・終点は反時計回りの始点)。
        // ベジェの逆順は制御点の 2 つを入れ替える。区間の列を逆向きにたどり、
        // 各区間の終点は 1 つ前の区間の終わり (最初は輪郭の始点)
        let ends: Vec<(i64, i64)> = junctions.clone();
        let first = junctions.last().copied().unwrap_or(start);
        let mut out: Vec<((i64, i64), u8)> = Vec::new();
        for (i, segment) in segments.iter().enumerate().rev() {
            // この区間の始まりは 1 つ前の区間の終わり (最初の区間なら輪郭の始点)
            let begin = if i == 0 { start } else { ends.get(i).copied().unwrap_or(start) };
            match segment {
                RoundRectSeg::Bezier(q) => {
                    out.push((q[1], PT_BEZIERTO));
                    out.push((q[0], PT_BEZIERTO));
                    out.push((begin, PT_BEZIERTO));
                }
                RoundRectSeg::Line(_) => {
                    out.push((begin, PT_LINETO));
                }
            }
        }
        emit_figure(ctx, dc, first, &out, &px);
    }
}

/// 図の点の列を記録へ写す — 始点を MOVETO で置き、残りを種類つきで足す (最後に閉じる印)。
///
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: 失敗しない
/// - 後: 点の列を足す
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, (i64, i64), &[((i64, i64), u8)], &F))]
fn emit_figure<F: Fn((i64, i64)) -> (f64, f64)>(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, start: (i64, i64), points: &[((i64, i64), u8)], px: &F) {
    let (sx, sy) = px(start);
    push(ctx, dc, sx, sy, PT_MOVETO);
    let n = points.len();
    for (i, &(p, kind)) in points.iter().enumerate() {
        let kind = if i.wrapping_add(1) == n { kind | PT_CLOSEFIGURE } else { kind };
        let (x, y) = px(p);
        push(ctx, dc, x, y, kind);
    }
}

/// 円弧系の図形の記録 — Arc (0)・Chord (1)・Pie (2)・ArcTo (3)。
///
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: 失敗しない
/// - 後: 弧をベジェに展開して足す。種類の規則で閉じる・中心に繋ぐ
/// - 変える: ctx
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, &ArcShape))]
pub(crate) fn record_arc_shape(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, shape: &ArcShape) {
    let (left, top, right, bottom) = shape.bx;
    let (sx, sy) = shape.start;
    let (ex, ey) = shape.end;
    let kind = shape.kind;
    // 箱と半径方向の点は入力 — 整数の装置に丸めてから装置の空間で生成する
    let (dl, dt, dr, db) = device_box(ctx, dc, left, top, right, bottom);
    if dr <= dl || db <= dt {
        // 空の箱は何も記録しない (kikizake path arcfix-0: 幅 0 の ellipse は path 0)
        return;
    }
    let (dsx, dsy) = transform_input(ctx, dc, sx, sy);
    let (dex, dey) = transform_input(ctx, dc, ex, ey);
    let as_i64 = |v: f64| crate::win::gdi32::xform::round_half_up(v - 0.5);
    let counterclockwise = ccw(ctx, dc);
    // win32k は反時計回りにだけ構築する — 時計回りは径の点を入れ替えて構築し逆順にたどる
    // (upstream の描画が gdiarc.golden で三者一致した規則)
    let (arc_start, arc_end) = if counterclockwise { ((dsx, dsy), (dex, dey)) } else { ((dex, dey), (dsx, dsy)) };
    let geometry = crate::win::gdi32::arc::arc_geometry_dir(
        "Arc",
        (as_i64(dl), as_i64(dt), as_i64(dr), as_i64(db)),
        (as_i64(arc_start.0), as_i64(arc_start.1)),
        (as_i64(arc_end.0), as_i64(arc_end.1)),
        !counterclockwise,
    );
    let Ok(geometry) = geometry else {
        return
    };
    let px = |p: (i64, i64)| (f64_from_i64(p.0) / 16.0, f64_from_i64(p.1) / 16.0);
    // 制御点の列をベジェの区間にほぐす (3n+1 点)。時計回りは逆順に制御点を入れ替える
    let controls = &geometry.controls;
    if controls.len() < 2 {
        return;
    }
    let mut chain: Vec<((i64, i64), u8)> = Vec::new();
    if counterclockwise {
        for seg in controls.windows(4).step_by(3) {
            if seg.len() == 4 {
                chain.push((seg.get(1).copied().unwrap_or((0, 0)), PT_BEZIERTO));
                chain.push((seg.get(2).copied().unwrap_or((0, 0)), PT_BEZIERTO));
                chain.push((seg.get(3).copied().unwrap_or((0, 0)), PT_BEZIERTO));
            }
        }
    } else {
        // 逆順 — 終点から始点へ。各区間の制御点 2 つを入れ替える
        let n = controls.len();
        let mut end = n.wrapping_sub(1);
        while end >= 3 {
            let c1 = controls.get(end.wrapping_sub(2)).copied().unwrap_or((0, 0));
            let c2 = controls.get(end.wrapping_sub(1)).copied().unwrap_or((0, 0));
            chain.push((c2, PT_BEZIERTO));
            chain.push((c1, PT_BEZIERTO));
            chain.push((controls.get(end.wrapping_sub(3)).copied().unwrap_or((0, 0)), PT_BEZIERTO));
            end = end.wrapping_sub(3);
        }
    }
    if chain.is_empty() {
        return;
    }
    // 弧の始点 — 反時計回りは最初の制御点・時計回りは最後の制御点
    let start_pt = if counterclockwise { controls.first().copied().unwrap_or((0, 0)) } else { controls.last().copied().unwrap_or((0, 0)) };
    let (sx0, sy0) = px(start_pt);
    // Arc では今の位置から線で繋ぐ — パスが空なら moveto。
    // ArcTo (種類 3) は必ず現在位置で始めて弧の始点まで線を引く (kikizake path arcpath-3:
    // 空のパスは (0,0) への moveto で始まり、弧の始点への線が入ってからベジェが続く)
    let empty = ctx.dll().dc_ref(Hgdi(dc)).is_none_or(|state| state.path.as_ref().is_none_or(|path| path.points.is_empty()));
    if kind == 3 {
        if empty {
            // 現在位置は論理の座標で追跡されている — 装置に変換して moveto
            let pos = ctx.dll().dc_ref(Hgdi(dc)).map_or([0, 0], |state| state.attributes.position);
            let (px0, py0) = transform_input(ctx, dc, pos[0], pos[1]);
            push(ctx, dc, px0, py0, PT_MOVETO);
        }
        push(ctx, dc, sx0, sy0, PT_LINETO);
    } else if empty || kind != 0 {
        push(ctx, dc, sx0, sy0, PT_MOVETO);
    } else {
        push(ctx, dc, sx0, sy0, PT_LINETO);
    }
    for &(p, kind2) in &chain {
        let (x, y) = px(p);
        push(ctx, dc, x, y, kind2);
    }
    if kind == 2 {
        // pie (種類 2) — 中心への線と閉じ
        let (ccx, ccy) = px(geometry.center);
        push(ctx, dc, ccx, ccy, PT_LINETO | PT_CLOSEFIGURE);
    } else if kind == 1 {
        // chord (種類 1) — 始点へ閉じる (close フラグだけ)
        if let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc))
            && let Some(path) = state.path.as_mut()
            && !path.points.is_empty()
            && let Some(last) = path.points.last_mut()
        {
            last.2 |= PT_CLOSEFIGURE;
        }
    }
}
