//! パスの塗りと輪郭 — FillPath・StrokePath・StrokeAndFillPath。
//! 走査は 28.4 固定小数点のまま (実機は POINTFIX のまま走査する — 整数に丸めると端がずれる)。

use sake_cpu::integer::saturating_i64_from_i128;

use super::{PT_CLOSEFIGURE, PT_MOVETO, PathData, close_flags, closed_path, discard_path, figures_scaled};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{FALSE, TRUE};
use crate::win::ctx::Ctx;
use crate::win::gdi32::draw::{Target, paint};
use crate::win::gdi32::surface::Area;
use crate::win::gdi32::{Brush, Gdi, Hgdi};
use crate::win::gdi32::draw::rop2;
use crate::win::gdi32::surface::Depth;

/// 走査線と辺の交差 — 厳密な有理数 x = num/den (den は正) と向き。
struct Crossing {
    num: i64,
    den: i64,
    updown: i64,
}

/// # 契約
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 図の線分をペンで引いてパスを消費し TRUE。閉じたパスが無ければ FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
pub(super) fn stroke_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    // 固定小数点のまま引く — 実機の StrokePath は主軸を整数の画素で進めて従軸を線形補間し
    // 半は上で丸める (draw-4-strokepath: 楕円の輪郭 20 画素で厳密一致)。整数に丸めてから引くと
    // 曲線の画素がずれる
    let figures = match closed_path(ctx, dc) {
        Some(path) => figures_scaled(&path.points),
        None => return Ok(Reply::Return(FALSE)),
    };
    let closed_flags = close_flags(ctx, dc);
    let target = crate::win::gdi32::draw::draw_target(ctx, "StrokePath", dc)?;
    let color = stroke_color(ctx, &target)?;
    for (figure, closed) in figures.iter().zip(closed_flags.iter().chain(std::iter::repeat(&false))) {
        for i in 0..figure.len().saturating_sub(1) {
            stroke_segment_fixed(ctx, &target, figure.get(i).copied().unwrap_or((0, 0)), figure.get(i.wrapping_add(1)).copied().unwrap_or((0, 0)), color)?;
        }
        if *closed && figure.len() >= 2 {
            let last = figure.get(figure.len().wrapping_sub(1)).copied().unwrap_or((0, 0));
            let first = figure.first().copied().unwrap_or((0, 0));
            if last != first {
                stroke_segment_fixed(ctx, &target, last, first, color)?;
            }
        }
    }
    discard_path(ctx, dc);
    Ok(Reply::Return(TRUE))
}

/// 輪郭の色 — ペンの色を画素の形式に。
///
/// # 契約
/// - 拒む: `pen_draw` の拒むものは `End`
/// - 後: ペンの色の生の値
///
/// 篩型で絞らない: 整数はどの値でも (色のビットを写すだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, &Target) -> Result<u32, End>)]
fn stroke_color(ctx: &Ctx<'_, '_, Gdi>, target: &Target) -> Result<u32, End> {
    let pen = crate::win::gdi32::draw::pen_draw(ctx, "StrokePath", &target.pixels, &target.dc)?;
    Ok(pen.color)
}

/// 28.4 固定小数点の線分を画素にする — 主軸を整数の画素で進め、従軸は厳密な有理数の
/// 補間で半は下に丸める (ceil(v-0.5))。向きは線分に従い、終わりの端は排他。
/// kikizake path random-0 (整数の折れ線) と draw-4-strokepath (分数の楕円) の両方で厳密一致。
///
/// # 契約
/// - 前: 座標は装置の 16 倍
/// - 拒む: 画素を書けなければ `End`
/// - 後: 線分の画素をペンで塗る
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗る途中で止まる
///
/// 篩型で絞らない: 整数はどの値でも (算術するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, (i64, i64), (i64, i64), u32) -> Result<(), End>)]
fn stroke_segment_fixed(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, p0: (i64, i64), p1: (i64, i64), color: u32) -> Result<(), End> {
    // 格子交差量子化 (GDI.LINE.GIQ — kikizake のモデル): 画素は線分がその菱形
    // (開いた |dx|+|y| < 1/2 に右と下の角を足したもの) を横切れば灯り、線分が菱形の
    // 中で終わるなら灯らない。ちょうど対角に沿う線は下の辺の規則
    let (dx, dy) = (i128::from(p1.0.wrapping_sub(p0.0)), i128::from(p1.1.wrapping_sub(p0.1)));
    if dx == 0 && dy == 0 {
        return Ok(());
    }
    let px = |v: i64| crate::win::division::floor_div(v, 16);
    let (x0, x1) = (px(p0.0.min(p1.0)).wrapping_sub(1), px(p0.0.max(p1.0)).wrapping_add(2));
    let (y0, y1) = (px(p0.1.min(p1.1)).wrapping_sub(1), px(p0.1.max(p1.1)).wrapping_add(2));
    let (ax, ay) = (i128::from(p0.0), i128::from(p0.1));
    let end = (i128::from(p1.0), i128::from(p1.1));
    let diagonal = dx.abs() == dy.abs() && p0.0.wrapping_add(if dx == dy { p0.1.wrapping_neg() } else { p0.1 }).rem_euclid(16) == 8;
    // 角 (x, y) が線分の上 — 共線で両端の間
    let on = |x: i128, y: i128| -> bool {
        let (ux, uy) = (x.wrapping_sub(ax), y.wrapping_sub(ay));
        dx.wrapping_mul(uy).wrapping_sub(dy.wrapping_mul(ux)) == 0 && (0..=dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))).contains(&ux.wrapping_mul(dx).wrapping_add(uy.wrapping_mul(dy)))
    };
    let inside = |p: (i128, i128), c: (i128, i128)| -> bool { p.0.wrapping_sub(c.0).abs().wrapping_add(p.1.wrapping_sub(c.1).abs()) < 8 || p == (c.0.wrapping_add(8), c.1) || p == (c.0, c.1.wrapping_add(8)) };
    // 線分から c への最小の L1 距離は端か x/y が c を横切るところ — t = n/d で比較
    let crosses = |c: (i128, i128)| -> bool {
        let (ox, oy) = (ax.wrapping_sub(c.0), ay.wrapping_sub(c.1));
        let mut ts: Vec<(i128, i128)> = vec![(0, 1), (1, 1)];
        if dx != 0 {
            ts.push(if dx > 0 { (ox.wrapping_neg(), dx) } else { (ox, dx.wrapping_neg()) });
        }
        if dy != 0 {
            ts.push(if dy > 0 { (oy.wrapping_neg(), dy) } else { (oy, dy.wrapping_neg()) });
        }
        ts.iter().any(|&(n, d)| (0..=d).contains(&n) && ox.wrapping_mul(d).wrapping_add(n.wrapping_mul(dx)).abs().wrapping_add(oy.wrapping_mul(d).wrapping_add(n.wrapping_mul(dy)).abs()) < 8i128.wrapping_mul(d)) || on(c.0.wrapping_add(8), c.1) || on(c.0, c.1.wrapping_add(8))
    };
    if diagonal {
        // 対角はどの開いた菱形にも触れない — 下の辺 (x-y なら左下・x+y なら右下) に
        // 沿う画素を灯す。ただし端を持つ画素は除く
        let (lo, hi) = (p0.0.min(p1.0), p0.0.max(p1.0));
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (cx, cy) = (x.wrapping_mul(16), y.wrapping_mul(16));
                let (ex0, ex1) = if dx == dy { (cx.wrapping_sub(8), cx) } else { (cx, cx.wrapping_add(8)) };
                let on_line = dx.wrapping_mul(i128::from(cy.wrapping_sub(p0.1))) == dy.wrapping_mul(i128::from((if dx == dy { cx.wrapping_sub(8) } else { cx.wrapping_add(8) }).wrapping_sub(p0.0)));
                if on_line && lo.max(ex0) <= hi.min(ex1) && !(ex0..=ex1).contains(&p1.0) {
                    paint_stroke_pixel(ctx, target, x, y, color)?;
                }
            }
        }
        return Ok(());
    }
    for y in y0..=y1 {
        for x in x0..=x1 {
            let c = (i128::from(x).wrapping_mul(16), i128::from(y).wrapping_mul(16));
            if crosses(c) && !inside(end, c) {
                paint_stroke_pixel(ctx, target, x, y, color)?;
            }
        }
    }
    Ok(())
}

/// 輪郭の 1 画素をペンで塗る — クリップで切って色を書く。
///
/// # 契約
/// - 前: 座標は装置の画素
/// - 拒む: 画素を書けなければ `End`
/// - 後: 画素をペンの色で塗る
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 整数はどの値でも (算術するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, i64, i64, u32) -> Result<(), End>)]
fn paint_stroke_pixel(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, x: i64, y: i64, color: u32) -> Result<(), End> {
    let area = Area { left: x, top: y, right: x.saturating_add(1), bottom: y.saturating_add(1) };
    for part in target.clip.intersect(area).areas().to_vec() {
        paint(ctx, &target.pixels, part, |_, _, _| Ok(color))?;
    }
    Ok(())
}

/// # 契約
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 図をブラシで塗ってパスを消費し TRUE。閉じたパスが無ければ FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
pub(super) fn fill_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    const API: &str = "FillPath";
    // 固定小数点 (1/16) のまま走査する — 実機の FillPath は領域と同じ走査規則
    // (draw-4-fillpath: 楕円の行の区間が RGNDATA と一致)。整数に丸めると左端がずれる
    let figures = match closed_path(ctx, dc) {
        Some(path) => figures_scaled(&path.points),
        None => return Ok(Reply::Return(FALSE)),
    };
    let winding = ctx.dll().dc_ref(Hgdi(dc)).is_some_and(|state| state.attributes.polyfill == 2);
    let target = crate::win::gdi32::draw::draw_target(ctx, API, dc)?;
    let brush = crate::win::gdi32::draw::selected_brush(ctx, &target.dc)?;
    let pat = crate::win::gdi32::draw::pattern(API, brush, &target.pixels, &target.dc.attributes)?;
    let hollow = matches!(brush, Brush::Hollow);
    let loops: Vec<Vec<(i64, i64)>> = figures.into_iter().filter(|figure| figure.len() >= 2).collect();
    if !loops.is_empty() {
        // 頂点が全部整数の画素なら整数の走査 (領域と同じく — kikizake rgn.rs)
        if loops.iter().all(|f| f.iter().all(|v| v.0 % 16 == 0 && v.1 % 16 == 0)) {
            let mut intloops: Vec<Vec<(i64, i64)>> = Vec::new();
            for f in loops {
                let mut inner: Vec<(i64, i64)> = Vec::new();
                for v in f {
                    inner.push((v.0 / 16, v.1 / 16));
                }
                intloops.push(inner);
            }
            scan_fill_integer(ctx, &target, &intloops, winding, &pat, hollow)?;
        } else {
            scan_fill_scaled(ctx, &target, &loops, winding, &pat, hollow)?;
        }
    }
    discard_path(ctx, dc);
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 図をブラシで塗り輪郭をペンで引いてパスを消費し TRUE。閉じたパスが無ければ FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
pub(super) fn stroke_and_fill_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    // 塗りと輪郭の両方 — パスは一度だけ消費するので内側で個別には捨てない
    let mut points = match closed_path(ctx, dc) {
        Some(path) => path.points.clone(),
        None => return Ok(Reply::Return(FALSE)),
    };
    fill_path(ctx, (dc,))?;
    // 塗りでパスは消えた — 輪郭は取っておいた点で引く。
    // StrokeAndFillPath の輪郭は全ての図を閉じる (draw-0-strokefill: 閉じ印の無い三角形でも
    // 閉じる辺が出る — StrokePath 単独では出ない)。図の終わり (次が moveto か終端) に印を足す
    let n = points.len();
    for i in 0..n {
        let figure_end = if i.wrapping_add(1) == n { true } else { points.get(i.wrapping_add(1)).is_some_and(|p| p.2 & 6 == PT_MOVETO) };
        if figure_end
            && let Some(p) = points.get_mut(i)
        {
            p.2 |= PT_CLOSEFIGURE;
        }
    }
    if let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
        state.path = Some(PathData { points, recording: false, pending_move: None });
    }
    stroke_path(ctx, (dc,))
}

/// 固定小数点の図を走査してブラシで塗る — 実機の FillPath は領域と同じ走査規則。
///
/// # 契約
/// - 前: `loops` の頂点は装置の 16 倍 (28.4)
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 図をブラシで塗る
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗る途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &[Vec<(i64, i64)>], bool, &crate::win::gdi32::draw::Pattern, bool) -> Result<(), End>)]
fn scan_fill_scaled(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, loops: &[Vec<(i64, i64)>], winding: bool, pat: &crate::win::gdi32::draw::Pattern, hollow: bool) -> Result<(), End> {
    if hollow {
        return Ok(());
    }
    for (ydev, xstart, xend) in fill_rows_scaled(loops, winding) {
        paint_pixels_row(ctx, target, xstart, xend, ydev, pat)?;
    }
    Ok(())
}

/// 走査線と辺の交差を集める — min(y1,y2) ≦ y < max(y1,y2) の辺で、位置は有理数。
///
/// # 契約
/// - 前: `loops` の頂点は装置の 16 倍 (28.4)
/// - 拒む: 失敗しない
/// - 後: 交差の列 (順序は辺の出た順)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&[Vec<(i64, i64)>], i64) -> Vec<Crossing>)]
fn row_crossings(loops: &[Vec<(i64, i64)>], y: i64) -> Vec<Crossing> {
    let mut crossings = Vec::new();
    for verts in loops {
        let n = verts.len();
        for i in 0..n {
            let Some(&(x1, y1)) = verts.get(i) else { continue };
            let next = if i.checked_add(1) == Some(n) { 0 } else { i.checked_add(1).unwrap_or(0) };
            let Some(&(x2, y2)) = verts.get(next) else { continue };
            if y1 == y2 {
                continue;
            }
            if y < y1.min(y2) || y >= y1.max(y2) {
                continue;
            }
            let dy = y2.saturating_sub(y1);
            let num = x1.saturating_mul(dy).saturating_add(y.saturating_sub(y1).saturating_mul(x2.saturating_sub(x1)));
            let (num, den) = if dy < 0 { (num.saturating_neg(), dy.saturating_neg()) } else { (num, dy) };
            crossings.push(Crossing { num, den, updown: if y2 > y1 { 1 } else { -1 } });
        }
    }
    crossings
}

/// 固定小数点の図の走査 — 行ごとの塗る区間を走査の順で返す純粋な計算。
/// 対にして塗る。ALTERNATE は偶奇、WINDING は向きの数が 0 でないところ。
/// 整数の画素 x で ceil(lo) 以上 ceil(hi) 未満を塗る (ちょうどの右端は外す —
/// kikizake lines-32 の polygon 60 件で測った規則)。
///
/// # 契約
/// - 前: `loops` の頂点は装置の 16 倍 (28.4)
/// - 拒む: 失敗しない
/// - 後: (行・左・右) の列を走査の順で返す
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&[Vec<(i64, i64)>], bool) -> Vec<(i64, i64, i64)>)]
fn fill_rows_scaled(loops: &[Vec<(i64, i64)>], winding: bool) -> Vec<(i64, i64, i64)> {
    let shift: u32 = 4;
    let step: i64 = 1i64 << shift;
    // 走査線の範囲 — 最初の走査線は ymin を含む最小の格子 (ちょうどならそれ自身)
    let mut ymin = 0i64;
    let mut ymax = 0i64;
    let mut any = false;
    for figure in loops {
        for p in figure {
            ymin = if any { ymin.min(p.1) } else { p.1 };
            ymax = if any { ymax.max(p.1) } else { p.1 };
            any = true;
        }
    }
    let mut rows = Vec::new();
    let mut y = ymin;
    let rem = y.checked_rem(step).unwrap_or(0);
    if rem != 0 {
        y = y.saturating_add(if rem < 0 { rem.wrapping_neg() } else { step.wrapping_sub(rem) });
    }
    while y < ymax {
        let crossings = row_crossings(loops, y);
        // 交差は先に画素に ceil してから対を組む — 厳密な有理数の順ではなく ceil 後の
        // 画素位置の順で、同じ画素では辺の向きで並べる (kikizake rgn.rs fix_polygon_rows)
        let scale128 = i128::from(step);
        let mut xs: Vec<(i64, i64)> = Vec::new();
        for c in &crossings {
            let num = i128::from(c.num).saturating_add(i128::from(c.den).saturating_mul(scale128)).saturating_sub(1);
            let den = i128::from(c.den).saturating_mul(scale128);
            let q = num.checked_div(den).unwrap_or(0);
            let floor = if num.checked_rem(den).unwrap_or(0) != 0 && ((num < 0) != (den < 0)) { q.saturating_sub(1) } else { q };
            let pixel = saturating_i64_from_i128(floor);
            xs.push((pixel, c.updown));
        }
        let spans = crate::win::gdi32::regions::pair_sorted_crossings_pub(&mut xs, winding);
        for (xstart, xend) in spans {
            let ydev = y.checked_div(step).unwrap_or(0);
            rows.push((ydev, xstart, xend));
        }
        y = y.saturating_add(step);
    }
    rows
}

/// 整数の頂点の図を整数の走査 (X11 式 Bresenham) で塗る — 頂点が全部整数の画素のときの
/// FillPath 系の規則 (kikizake rgn.rs — 厳密な有理数の交差とは別の進め方)。
///
/// # 契約
/// - 前: `loops` の頂点は画素の整数
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 図をブラシで塗る
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗る途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &[Vec<(i64, i64)>], bool, &crate::win::gdi32::draw::Pattern, bool) -> Result<(), End>)]
fn scan_fill_integer(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, loops: &[Vec<(i64, i64)>], winding: bool, pat: &crate::win::gdi32::draw::Pattern, hollow: bool) -> Result<(), End> {
    if hollow {
        return Ok(());
    }
    let areas = crate::win::gdi32::regions::polygon_rows_integer_pub(loops, winding);
    for area in areas {
        let mut y = area.top;
        while y < area.bottom {
            paint_pixels_row(ctx, target, area.left, area.right, y, pat)?;
            y = y.saturating_add(1);
        }
    }
    Ok(())
}

/// 一行の画素をブラシと rop2 で塗る — 走査の二系統 (有理数の交差・整数の Bresenham) に
/// 共通の画素機構。16 ビットの R2_NOTCOPYPEN では、塗りは奇数の x でブラシでなく黒 (0) を
/// 演算子にする (kikizake random-34 を実機で測定: 偶数の x が ~ブラシ・奇数が ~0 = ffff)。
/// 転送先を見る ROP (NAND など) では出ず、24 ビットや矩形の塗りでも出ない。
///
/// # 契約
/// - 前: xstart..xend は装置の画素、ydev は行
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: クリップと交わる部分を画素ごとに塗る
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗る途中で止まる
///
/// 篩型で絞らない: 座標はどの値でも (算術するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, i64, i64, i64, &crate::win::gdi32::draw::Pattern) -> Result<(), End>)]
fn paint_pixels_row(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, xstart: i64, xend: i64, ydev: i64, pat: &crate::win::gdi32::draw::Pattern) -> Result<(), End> {
    let mode = target.dc.attributes.rop2;
    let alternate = matches!(target.pixels.layout().depth(), Depth::Rgb555 | Depth::Rgb565) && mode == 4;
    let mut x = xstart;
    while x < xend {
        let area = Area { left: x, top: ydev, right: x.saturating_add(1), bottom: ydev.saturating_add(1) };
        for part in target.clip.intersect(area).areas() {
            let part = *part;
            paint(ctx, &target.pixels, part, |px, py, old| {
                let operand = if alternate && px & 1 == 1 { 0 } else { pat.at(px, py) };
                Ok(rop2(mode, operand, old))
            })?;
        }
        x = x.saturating_add(1);
    }
    Ok(())
}
