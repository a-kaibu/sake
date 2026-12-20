//! 図形: Rectangle・Arc・ArcTo・Chord・Pie・Ellipse・RoundRect (28.4 の固定小数点の走査)。
use crate::win::division::{ceil_div, floor_div};
use super::*;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// GDI の Rectangle: 枠をペンで、中をブラシで塗る。
///
/// 実機で測った規則 (guest/gdiline.golden): 逆転は正規化し、中は右と下の縁だけを除く。
///
/// # 契約
/// - 拒む: DC でない、実線でないか太いペン、色表が空の DIB、帯を読み書きできなければ `End`
/// - 後: 枠をペンの色・中をブラシで塗って TRUE。DC が NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn rectangle(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "Rectangle";
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let target = draw_target(ctx, API, dc)?;
    let pen = pen_draw(ctx, API, &target.pixels, &target.dc)?;
    let (l, t) = target.dc.device(left.cast_signed(), top.cast_signed());
    let (r, b) = target.dc.device(right.cast_signed(), bottom.cast_signed());
    // 逆なら正規化する。幅か高さが 0 なら枠も中も描かず TRUE (kikizake lines-32 の rect-both で測定)。
    let (l, r) = if r < l { (r, l) } else { (l, r) };
    let (t, b) = if b < t { (b, t) } else { (t, b) };
    if r == l || b == t {
        return Ok(Reply::Return(TRUE));
    }
    if pen.style & 0xF == 6 && let Some((width, _, _)) = wide_pen_spec(API, &pen)? {
        draw_insideframe_rectangle(ctx, API, &target, Area { left: l, top: t, right: r, bottom: b }, &pen, width)?;
        return Ok(Reply::Return(TRUE));
    }
    let frame = pen_frame(ctx, API, &target.pixels, &target.dc)?;
    // 中は枠の内側だけ。PS_NULL では枠が無いので [l, r-1) × [t, b-1) まで広がる
    // (kikizake lines-32 の rect-nopen と random 系列で測定)。
    let brush = selected_brush(ctx, &target.dc)?;
    let inset = i64::from(frame.is_some());
    let area = Area { left: l.saturating_add(inset), top: t.saturating_add(inset), right: r.saturating_sub(1), bottom: b.saturating_sub(1) };
    if !matches!(brush, Brush::Hollow) {
        fill_shape(ctx, API, &target, area, brush)?;
    }
    if let Some(color) = frame {
        // 枠は角を結ぶ閉じた折れ線: (l,t)→(r-1,t)→(r-1,b-1)→(l,b-1)→(l,t)。
        // 線の規則 (終点を含まない) で、角は辺の始点として一度ずつ灯る (kikizake lines の実機)。
        let right_edge = r.saturating_sub(1);
        let bottom_edge = b.saturating_sub(1);
        for ((x0, y0), (x1, y1)) in [((l, t), (right_edge, t)), ((right_edge, t), (right_edge, bottom_edge)), ((right_edge, bottom_edge), (l, bottom_edge)), ((l, bottom_edge), (l, t))] {
            draw_line(ctx, &target, (x0, y0), (x1, y1), color)?;
        }
    }
    Ok(Reply::Return(TRUE))
}

/// Arc・Chord・Pie の共通の描画。kind は 0 が弧だけ、1 が弦、2 が中心への扇。
/// # 契約
/// - 拒む: DC でない、実線でないか太いペン、帯を読み書きできなければ `End`
/// - 後: 弧・弦・扇を描いて TRUE。NULL の DC なら FALSE @test(sake::guests gdiarc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, [u32; 9], u32) -> Result<Reply, End>)]
pub(super) fn draw_arc_shape(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, args: [u32; 9], kind: u32) -> Result<Reply, End> {
    let [dc, left, top, right, bottom, sx, sy, ex, ey] = args;
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let target = draw_target(ctx, api, dc)?;
    let (l, t) = target.dc.device(left.cast_signed(), top.cast_signed());
    let (r, b) = target.dc.device(right.cast_signed(), bottom.cast_signed());
    let (xs, ys) = target.dc.device(sx.cast_signed(), sy.cast_signed());
    let (xe, ye) = target.dc.device(ex.cast_signed(), ey.cast_signed());
    if r <= l || b <= t {
        return Ok(Reply::Return(TRUE));
    }
    let frame = pen_frame(ctx, api, &target.pixels, &target.dc)?;
    let brush = selected_brush(ctx, &target.dc)?;
    let (arc_start, arc_end) = if target.dc.attributes.arc_direction == 2 { ((xe, ye), (xs, ys)) } else { ((xs, ys), (xe, ye)) };
    let mut geometry = arc::arc_geometry(api, l, t, r, b, arc_start, arc_end)?;
    if target.dc.attributes.arc_direction == 2 {
        geometry.flattened.reverse();
    }
    let mut outline = geometry.flattened.clone();
    if kind == 2 {
        outline.push(geometry.center);
    }
    if kind != 0 {
        if let Some(&first) = geometry.flattened.first() {
            outline.push(first);
        }
        if !matches!(brush, Brush::Hollow) {
            let rows = fixed_polygon_rows(std::slice::from_ref(&outline), target.dc.attributes.polyfill == 2, 0..i64::from(target.pixels.layout().height()));
            fill_fixed_rows(ctx, api, &target, &rows, brush)?;
        }
    }
    if let Some(color) = frame {
        paint_fixed_polyline(ctx, &target, &outline, color)?;
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の Arc: 楕円の弧をペンで引く。
///
/// # 契約
/// - 拒む: DC でない、実線でないか太いペン、帯を読み書きできなければ `End`
/// - 後: 弧を引いて TRUE。NULL の DC なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn arc(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, sx, sy, ex, ey): (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    draw_arc_shape(ctx, "Arc", [dc, left, top, right, bottom, sx, sy, ex, ey], 0)
}

/// GDI の ArcTo: 楕円の弧をペンで引き、現在の位置から弧の始点へ線を引いて、位置を弧の終点にする。
///
/// 接続線は径の点と楕円の交わりを最も近い整数へ丸めた点へ引く。線の真ん中ちょうどは
/// 通常の LineTo と反対側へ丸める。位置は終点の交わりを切り捨てた整数 (guest/gdiarc.golden)。
///
/// # 契約
/// - 拒む: DC でない、実線でないか太いペン、帯を読み書きできなければ `End`
/// - 後: 線と弧を引いて位置を終点にして TRUE。NULL の DC なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn arc_to(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, sx, sy, ex, ey): (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ArcTo";
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let target0 = draw_target(ctx, API, dc)?;
    let (l, t) = target0.dc.device(left.cast_signed(), top.cast_signed());
    let (r, b) = target0.dc.device(right.cast_signed(), bottom.cast_signed());
    let (xs, ys) = target0.dc.device(sx.cast_signed(), sy.cast_signed());
    let (xe, ye) = target0.dc.device(ex.cast_signed(), ey.cast_signed());
    if r <= l || b <= t {
        return Ok(Reply::Return(TRUE));
    }
    let (arc_start, arc_end) = if target0.dc.attributes.arc_direction == 2 { ((xe, ye), (xs, ys)) } else { ((xs, ys), (xe, ye)) };
    let mut geometry = arc::arc_geometry(API, l, t, r, b, arc_start, arc_end)?;
    if target0.dc.attributes.arc_direction == 2 {
        geometry.flattened.reverse();
    }
    if let Some(color) = pen_frame(ctx, API, &target0.pixels, &target0.dc)? {
        let pos = target0.dc.attributes.position;
        let (px, py) = target0.dc.device(pos[0], pos[1]);
        let mut line = vec![(px.saturating_mul(16), py.saturating_mul(16))];
        line.extend(geometry.flattened.iter().copied());
        paint_fixed_polyline(ctx, &target0, &line, color)?;
    }
    let end_fixed = if target0.dc.attributes.arc_direction == 2 { geometry.controls.first() } else { geometry.controls.last() };
    if let Some(&(xfix, yfix)) = end_fixed {
        let logical = [
            i32::try_from(floor_div(xfix, 16).saturating_add(i64::from(target0.dc.window.0)).saturating_sub(i64::from(target0.dc.viewport.0))).unwrap_or(0),
            i32::try_from(floor_div(yfix, 16).saturating_add(i64::from(target0.dc.window.1)).saturating_sub(i64::from(target0.dc.viewport.1))).unwrap_or(0),
        ];
        if let Some(current) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
            current.attributes.position = logical;
        }
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の Chord: 楕円の弧と弦で囲んだ中を塗り、輪郭をペンで引く。
///
/// # 契約
/// - 拒む: DC でない、実線でないか太いペン、帯を読み書きできなければ `End`
/// - 後: 測った規則で塗って輪郭を引き TRUE。NULL の DC なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn chord(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, sx, sy, ex, ey): (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    draw_arc_shape(ctx, "Chord", [dc, left, top, right, bottom, sx, sy, ex, ey], 1)
}

/// GDI の Pie: 楕円の弧と中心への線で囲んだ中を塗り、輪郭をペンで引く。
///
/// # 契約
/// - 拒む: DC でない、実線でないか太いペン、帯を読み書きできなければ `End`
/// - 後: 測った規則で塗って輪郭を引き TRUE。NULL の DC なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn pie(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, sx, sy, ex, ey): (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    draw_arc_shape(ctx, "Pie", [dc, left, top, right, bottom, sx, sy, ex, ey], 2)
}

/// 楕円のベジェの制御点が辺から入る距離 `value × (7 − 4√2) / divisor` の床。
///
/// # 契約
/// - 前: `value >= 0`, `divisor > 0`
/// - 拒む: 失敗しない
/// - 後: 無理数の正確な床。`value` が 0 なら 0
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64, i64) -> i64)]
pub(super) fn ellipse_inset_floor(value: i64, divisor: i64) -> i64 {
    if value <= 0 || divisor <= 0 {
        return 0;
    }
    let v = i128::from(value);
    let square = v.saturating_mul(v).saturating_mul(32).isqrt();
    let n = v.saturating_mul(7).saturating_sub(square);
    i64::try_from(floor_div(n.saturating_sub(1), i128::from(divisor))).unwrap_or(i64::MAX)
}

/// 符号つきの幅の制御点の距離。`up` なら正の側で天井にする。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 幅を 6 で割る距離の符号つきの丸め
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64, bool) -> i64)]
pub(super) fn ellipse_signed_inset(value: i64, up: bool) -> i64 {
    let floor = if value >= 0 { ellipse_inset_floor(value, 6) } else { ellipse_inset_floor(value.saturating_neg(), 6).saturating_add(1).saturating_neg() };
    floor.saturating_add(i64::from(up && value != 0))
}

/// i64 の下位 32 ビットを i32 のビット列として読む。
///
/// # 契約
/// - 後: 32 ビットに折り返した値
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64) -> i32)]
pub(super) fn wrap_i32(value: i64) -> i32 {
    let masked = value & 0xffff_ffff;
    let bits = u32::try_from(masked).unwrap_or(0);
    bits.cast_signed()
}

/// Ellipse の 1 軸の 28.4 の両端。GDI と同じく 32 ビットで折り返す。
/// 右と下は排他なので、正の幅では終端を 1 画素内へ入れる。
///
/// # 契約
/// - 前: `lo <= hi`
/// - 拒む: 失敗しない
/// - 後: 28.4 の両端。幅が 0 か 32 ビットの半周なら `None`
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64, i64) -> Option<(i32, i32)>)]
pub(super) fn ellipse_axis_fixed(lo: i64, hi: i64) -> Option<(i32, i32)> {
    let a = wrap_i32(lo).wrapping_mul(16);
    let b = wrap_i32(hi).wrapping_mul(16);
    let width = b.wrapping_sub(a);
    if width == 0 || width == i32::MIN {
        return None;
    }
    if width > 0 {
        return Some((a, b.wrapping_sub(16)));
    }
    Some((a.wrapping_sub(16), b))
}

/// Ellipse の 4 つの 3 次ベジェをつないだ 13 の点 (28.4)。右端の中ほどから反時計回り。
///
/// # 契約
/// - 前: `l <= r`, `t <= b` の装置の画素の座標
/// - 拒む: 失敗しない
/// - 後: 13 の点。幅か高さが 0 か 32 ビットの半周なら `None`
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64, i64, i64, i64) -> Option<[(i64, i64); 13]>)]
pub(super) fn ellipse_points_fixed(l: i64, t: i64, r: i64, b: i64) -> Option<[(i64, i64); 13]> {
    let (fl, fr) = ellipse_axis_fixed(l, r)?;
    let (ft, fb) = ellipse_axis_fixed(t, b)?;
    let vx = fr.wrapping_sub(fl);
    let vy = fb.wrapping_sub(ft);
    let cx = fl.wrapping_add(vx.checked_div(2).unwrap_or(0));
    let cy = ft.wrapping_add(vy.checked_div(2).unwrap_or(0));
    let dx = i32::try_from(ellipse_signed_inset(i64::from(vx), false)).unwrap_or(i32::MAX);
    let dy = i32::try_from(ellipse_signed_inset(i64::from(vy), true)).unwrap_or(i32::MAX);
    let xp = fr.wrapping_sub(dx);
    let xm = fl.wrapping_add(dx);
    let ym = ft.wrapping_add(dy);
    let yp = fb.wrapping_sub(dy);
    let points = [(fr, cy), (fr, ym), (xp, ft), (cx, ft), (xm, ft), (fl, ym), (fl, cy), (fl, yp), (xm, fb), (cx, fb), (xp, fb), (fr, yp), (fr, cy)];
    Some(points.map(|(x, y)| (i64::from(x), i64::from(y))))
}

/// 楕円の 4 つのベジェを平坦化し、最初の点を含む閉じた折れ線にする。
///
/// # 契約
/// - 前: `points` は `ellipse_points_fixed` の 13 点
/// - 拒む: `bezier_flatten_hfd` の拒むものは `End`
/// - 後: 最初の点と各ベジェの終点までの点をつないだ列
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, [(i64, i64); 13]) -> Result<Vec<(i64, i64)>, End>)]
pub(super) fn flatten_ellipse_fixed(api: &'static str, points: [(i64, i64); 13]) -> Result<Vec<(i64, i64)>, End> {
    let mut out = vec![points[0]];
    for curve in 0usize..4 {
        let at = curve.checked_mul(3).ok_or(state("楕円のベジェ"))?;
        let point = |index: usize| points.get(index).copied().ok_or(state("楕円のベジェ"));
        let q = [point(at)?, point(at.saturating_add(1))?, point(at.saturating_add(2))?, point(at.saturating_add(3))?];
        out.extend(bezier_flatten_hfd(api, q)?);
    }
    Ok(out)
}


/// 28.4 の多角形の水平でない辺。
///
/// # 契約
/// - 前: 頂点は 28.4 固定小数点
/// - 拒む: なし
/// - 後: 各閉じた loop の辺を順に並べ、水平の辺を除いた列
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn<P>(&[P]) -> Vec<((i128, i128), (i128, i128))>)]
pub(super) fn fixed_edges<P: AsRef<[(i64, i64)]>>(polys: &[P]) -> Vec<((i128, i128), (i128, i128))> {
    let mut edges = Vec::new();
    for p in polys.iter().map(AsRef::as_ref).filter(|p| p.len() >= 2) {
        let mut push = |a: (i64, i64), b: (i64, i64)| {
            if a.1 != b.1 {
                edges.push(((i128::from(a.0), i128::from(a.1)), (i128::from(b.0), i128::from(b.1))));
            }
        };
        for pair in p.windows(2) {
            let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else { continue };
            push(a, b);
        }
        let (Some(&first), Some(&last)) = (p.first(), p.last()) else { continue };
        push(last, first);
    }
    edges
}

/// 領域やパスの走査で塗る画素の値。16 ビットの面で R2_NOTCOPYPEN だけ、GDI は 2 画素の
/// 上位側の色を 0 として混ぜるので、偶数 x ではブラシの反転、奇数 x では白になる
/// (kikizake lines の random-34 と rop4 probe で実測)。Rectangle の中の塗りには無い規則。
///
/// # 契約
/// - 前: `x` は装置の画素の列。`pattern` はブラシの転送先の画素の値
/// - 拒む: なし
/// - 後: DC の ROP2 で混ぜた値
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Target, u32, u32, u32) -> u32)]
pub(super) const fn scan_fill_value(target: &Target, x: u32, pattern: u32, old: u32) -> u32 {
    let mode = target.dc.attributes.rop2;
    if mode == 4 && matches!(target.pixels.layout().depth(), Depth::Rgb555 | Depth::Rgb565) {
        return if x & 1 == 0 { !pattern } else { !0 };
    }
    rop2(mode, pattern, old)
}

/// 28.4 の頂点の多角形を、画素の上端の走査線で塗る行ごとの区間にする。
///
/// # 契約
/// - 前: 頂点は 28.4 固定小数点。`rows_to_draw` は装置の行の範囲
/// - 拒む: なし
/// - 後: 行ごとの `[左, 右)` の区間。ALTERNATE は偶奇、WINDING は向きの数
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn<P>(&[P], bool, std::ops::Range<i64>) -> Vec<(i64, Vec<(i64, i64)>)>)]
pub(super) fn fixed_polygon_rows<P: AsRef<[(i64, i64)]>>(polys: &[P], winding: bool, rows_to_draw: std::ops::Range<i64>) -> Vec<(i64, Vec<(i64, i64)>)> {
    let edges = fixed_edges(polys);
    let Some(lo) = edges.iter().map(|e| e.0.1.min(e.1.1)).min() else { return Vec::new() };
    let hi = edges.iter().map(|e| e.0.1.max(e.1.1)).max().unwrap_or(lo);
    let first = floor_div(lo, 16).max(i128::from(rows_to_draw.start));
    let end = floor_div(hi, 16).saturating_add(2).min(i128::from(rows_to_draw.end));
    let mut rows = Vec::new();
    for y128 in first..end {
        let yc = y128.saturating_mul(16);
        let mut xs: Vec<(i128, i128)> = Vec::new();
        for &((x0, y0), (x1, y1)) in &edges {
            if (y0 <= yc && yc < y1) || (y1 <= yc && yc < y0) {
                let den0 = y1.saturating_sub(y0);
                let num = x0.saturating_mul(den0).saturating_add(x1.saturating_sub(x0).saturating_mul(yc.saturating_sub(y0)));
                let (num, den) = if den0 < 0 { (num.saturating_neg(), den0.saturating_neg()) } else { (num, den0) };
                xs.push((ceil_div(num, den.saturating_mul(16)), if y1 > y0 { 1 } else { -1 }));
            }
        }
        xs.sort_unstable();
        let mut spans: Vec<(i64, i64)> = Vec::new();
        {
            let spans_ref = &mut spans;
            let mut push = |a: i128, b: i128| {
                if b > a {
                    let (a, b) = (i64::try_from(a).unwrap_or(i64::MIN), i64::try_from(b).unwrap_or(i64::MAX));
                    match spans_ref.last_mut() {
                        Some(last) if last.1 >= a => last.1 = last.1.max(b),
                        _ => spans_ref.push((a, b)),
                    }
                }
            };
            if winding {
                let mut depth = 0i128;
                let mut from = 0i128;
                for &(x, direction) in &xs {
                    if depth == 0 {
                        from = x;
                    }
                    depth = depth.saturating_add(direction);
                    if depth == 0 {
                        push(from, x);
                    }
                }
            } else {
                let (pairs, _) = xs.as_chunks::<2>();
                for &[a, b] in pairs {
                    push(a.0, b.0);
                }
            }
        }
        if !spans.is_empty() {
            rows.push((i64::try_from(y128).unwrap_or(i64::MAX), spans));
        }
    }
    rows
}

/// 28.4 の走査で得た行の区間をブラシで塗る。
///
/// # 契約
/// - 前: `target` は用意済み
/// - 拒む: 中空でないブラシを作れない、帯を読み書きできなければ `End`
/// - 後: 行ごとの区間を塗る。中空なら何もしない
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, &[(i64, Vec<(i64, i64)>)], Brush) -> Result<(), End>)]
pub(super) fn fill_fixed_rows(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, rows: &[(i64, Vec<(i64, i64)>)], brush: Brush) -> Result<(), End> {
    if matches!(brush, Brush::Hollow) {
        return Ok(());
    }
    let pat = pattern(api, brush, &target.pixels, &target.dc.attributes)?;
    fill_fixed_rows_pattern(ctx, target, rows, &pat)
}

/// 28.4 の走査で得た行の区間を、用意済みの模様で塗る。
///
/// # 契約
/// - 前: `target` は用意済み
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 行ごとの区間を DC の ROP2 で塗る
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &[(i64, Vec<(i64, i64)>)], &Pattern) -> Result<(), End>)]
pub(super) fn fill_fixed_rows_pattern(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, rows: &[(i64, Vec<(i64, i64)>)], pat: &Pattern) -> Result<(), End> {
    for (y, spans) in rows {
        for (left, right) in spans {
            let area = Area { left: *left, top: *y, right: *right, bottom: y.checked_add(1).ok_or(state("図形の行"))? };
            for part in target.clip.intersect(area).areas() {
                let part = *part;
                paint(ctx, &target.pixels, part, |px, py, old| Ok(scan_fill_value(target, px, pat.at(px, py), old)))?;
            }
        }
    }
    Ok(())
}

/// 28.4 の閉じた折れ線の中をブラシで塗り、輪郭をペンでなぞる。
///
/// # 契約
/// - 前: `line` は 28.4 固定小数点の閉じた折れ線。`frame` はペンの色 (PS_NULL なら `None`)
/// - 拒む: 中空でないブラシを作れない、座標の計算か帯の読み書きが失敗すれば `End`
/// - 後: 平坦化した形を走査線で塗り、輪郭を grid intersect quantization の線で書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の画素を書いた後で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, &[(i64, i64)], Brush, Option<u32>) -> Result<(), End>)]
pub(super) fn fill_and_stroke_fixed(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, line: &[(i64, i64)], brush: Brush, frame: Option<u32>) -> Result<(), End> {
    if !matches!(brush, Brush::Hollow) {
        let rows = fixed_polygon_rows(std::slice::from_ref(&line), target.dc.attributes.polyfill == 2, 0..i64::from(target.pixels.layout().height()));
        fill_fixed_rows(ctx, api, target, &rows, brush)?;
    }
    if let Some(color) = frame {
        paint_fixed_polyline(ctx, target, line, color)?;
    }
    Ok(())
}

/// 28.4 の折れ線を化粧ペンでなぞる。
///
/// # 契約
/// - 前: `points` は 28.4 固定小数点の連なった頂点
/// - 拒む: 座標の計算か帯の読み書きが失敗すれば `End`
/// - 後: 隣り合う点を grid intersect quantization の線で書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &[(i64, i64)], u32) -> Result<(), End>)]
pub(super) fn paint_fixed_polyline(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, points: &[(i64, i64)], color: u32) -> Result<(), End> {
    for pair in points.windows(2) {
        let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else { continue };
        for (x, y) in giq_line_spots(a, b)? {
            paint_pixel(ctx, target, x, y, color)?;
        }
    }
    Ok(())
}

/// GDI の Ellipse: 楕円の中をブラシで塗り、枠をペンで引く。
///
/// 実機で測った規則 (guest/gdicurve.golden と kikizake の GDI.SHAPE.ELLIPSEPEN):
/// - ペンがあるとき、楕円はパスの Ellipse と同じ 4 つの 3 次ベジェ (28.4) で、
///   HFD に平坦化した折れ線を grid intersect quantization の化粧線でなぞる。
/// - ブラシもあるとき、先に平坦化した形を 28.4 の走査で塗り、その輪郭をペンでなぞる。
/// - PS_NULL では中だけを塗る。その中は CreateEllipticRgn と同じ行の区間。
/// - DC が NULL なら FALSE。幅か高さが 0 でも TRUE。
///
/// # 契約
/// - 拒む: DC でない、実線でないか太いペン、色表が空の DIB、帯を読み書きできなければ `End`
/// - 後: 測った規則で中を塗り枠を引いて TRUE。DC が NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn ellipse(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "Ellipse";
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let target = draw_target(ctx, API, dc)?;
    let (l0, t0) = target.dc.device(left.cast_signed(), top.cast_signed());
    let (r0, b0) = target.dc.device(right.cast_signed(), bottom.cast_signed());
    let (l, r) = (l0.min(r0), l0.max(r0));
    let (t, b) = (t0.min(b0), t0.max(b0));
    let width = r.checked_sub(l).ok_or(state("楕円の大きさ"))?;
    let height = b.checked_sub(t).ok_or(state("楕円の大きさ"))?;
    if width <= 0 || height <= 0 {
        return Ok(Reply::Return(TRUE));
    }
    let frame = pen_frame(ctx, API, &target.pixels, &target.dc)?;
    let brush = selected_brush(ctx, &target.dc)?;
    if frame.is_none() {
        if matches!(brush, Brush::Hollow) {
            return Ok(Reply::Return(TRUE));
        }
        for (row, x0, x1) in crate::win::gdi32::regions::elliptic_rows(width, height) {
            let area = Area {
                left: l.saturating_add(x0),
                top: t.saturating_add(row),
                right: l.saturating_add(x1),
                bottom: t.saturating_add(row).saturating_add(1),
            };
            fill(ctx, API, &target, area, brush, PATCOPY)?;
        }
        return Ok(Reply::Return(TRUE));
    }
    let Some(points) = ellipse_points_fixed(l, t, r, b) else {
        return Ok(Reply::Return(TRUE));
    };
    let line = flatten_ellipse_fixed(API, points)?;
    fill_and_stroke_fixed(ctx, API, &target, &line, brush, frame)?;
    Ok(Reply::Return(TRUE))
}

/// GDI の RoundRect: 丸い角の矩形の中をブラシで塗り、枠をペンで引く。
///
/// 角は中点楕円の外側の弧、まっすぐな辺はその間を結ぶ (guest/gdiround.golden)。
///
/// # 契約
/// - 拒む: DC でない、実線でないか太いペン、色表が空の DIB、帯を読み書きできなければ `End`
/// - 後: 測った規則で中を塗り枠を引いて TRUE。DC が NULL なら FALSE。角が 0x0 なら Rectangle と同じ
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn round_rect(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, corner_w, corner_h): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RoundRect";
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if corner_w == 0 || corner_h == 0 {
        return rectangle(ctx, (dc, left, top, right, bottom));
    }
    let target = draw_target(ctx, API, dc)?;
    let (l, t) = target.dc.device(left.cast_signed(), top.cast_signed());
    let (r, b) = target.dc.device(right.cast_signed(), bottom.cast_signed());
    if r <= l || b <= t {
        return Ok(Reply::Return(TRUE));
    }
    let frame = pen_frame(ctx, API, &target.pixels, &target.dc)?;
    let brush = selected_brush(ctx, &target.dc)?;
    let line = arc::roundrect_geometry(API, l, t, r, b, (corner_w.cast_signed(), corner_h.cast_signed()))?;
    let mut outline = line;
    if let Some(first) = outline.first().copied() {
        outline.push(first);
    }
    fill_and_stroke_fixed(ctx, API, &target, &outline, brush, frame)?;
    Ok(Reply::Return(TRUE))
}
