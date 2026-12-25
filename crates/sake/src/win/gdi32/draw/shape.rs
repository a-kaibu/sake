//! 図形: Rectangle・Arc・ArcTo・Chord・Pie・Ellipse・RoundRect (28.4 の固定小数点の走査)。
use crate::win::args::{Coord, Extent, Hdc};
use crate::win::division::floor_div;
use super::*;
use crate::win::gdi32::mapping::{Lay, Shift};
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// DC `dc` の描く先と、対角の二点の装置の座標を囲む箱 (二点はどの順でもよい)。DC が NULL なら FALSE、幅か高さが 0 なら何も描かず TRUE が図形の答え。
fn boxed(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc, (left, top, right, bottom): (Coord, Coord, Coord, Coord), place: impl FnOnce(&Ctx<'_, '_, Gdi>, &Target) -> Result<Lay, End>) -> Result<Result<(Target, Area), Reply>, End> {
    if dc.0 == 0 {
        return Ok(Err(Reply::Return(FALSE)));
    }
    let target = draw_target(ctx, api, dc.0)?;
    let lay = place(ctx, &target)?;
    let [from, to] = [lay.point(left.0, top.0), lay.point(right.0, bottom.0)];
    let area = Area { left: from.0.min(to.0), top: from.1.min(to.1), right: from.0.max(to.0), bottom: from.1.max(to.1) };
    Ok(if area.left == area.right || area.top == area.bottom { Err(Reply::Return(TRUE)) } else { Ok((target, area)) })
}

/// GDI の Rectangle: 枠をペンで、中をブラシで塗る。
///
/// 実機で測った規則 (guest/gdiline.golden): 逆転は正規化し、中は右と下の縁だけを除く。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn rectangle(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom): (Hdc, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    const API: &str = "Rectangle";
    // 幅か高さが 0 なら枠も中も描かず TRUE (kikizake lines-32 の rect-both で測定)。
    let (target, Area { left: l, top: t, right: r, bottom: b }) = match boxed(ctx, API, dc, (left, top, right, bottom), |ctx, target| lay(ctx, API, target, Drawn::Frame(&pen_draw(ctx, API, target)?)))? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    let pen = pen_draw(ctx, API, &target)?;
    if pen.style & 0xF == 6 && let Some((width, _, _)) = wide_pen_spec(API, &pen)? {
        draw_insideframe_rectangle(ctx, API, &target, Area { left: l, top: t, right: r, bottom: b }, &pen, width)?;
        return Ok(Reply::Return(TRUE));
    }
    let frame = pen_frame(ctx, API, &target)?;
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

/// 外接の矩形と始点・終点 (論理の座標) の弧を、DC の弧の向きに合わせて作る。時計回り (2) なら
/// 終点から始点へ作って、平坦化した点を逆に並べる。
fn directed_arc(dc: &crate::win::gdi32::DcState, shift: Shift, [left, top, right, bottom, sx, sy, ex, ey]: [i32; 8]) -> Option<arc::ArcGeometry> {
    let [(l, t), (r, b), start, end] = shift.points([(left, top), (right, bottom), (sx, sy), (ex, ey)]);
    if r <= l || b <= t {
        return None;
    }
    let clockwise = dc.attributes.arc_direction == 2;
    let (arc_start, arc_end) = if clockwise { (end, start) } else { (start, end) };
    let mut geometry = arc::arc_geometry(l, t, r, b, arc_start, arc_end);
    if clockwise {
        geometry.flattened.reverse();
    }
    Some(geometry)
}

/// Arc・Chord・Pie の共通の描画。kind は 0 が弧だけ、1 が弦、2 が中心への扇。
/// # 契約
/// - 拒む: DC でない、実線でないか太いペン、帯を読み書きできなければ `End`
/// - 後: 弧・弦・扇を描いて TRUE。NULL の DC なら FALSE @test(sake::guests gdiarc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hdc, [i32; 8], u32) -> Result<Reply, End>)]
pub(super) fn draw_arc_shape(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc, corners: [i32; 8], kind: u32) -> Result<Reply, End> {
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let target = draw_target(ctx, api, dc.0)?;
    let Some(geometry) = directed_arc(&target.dc, target.dc.shift(api)?, corners) else {
        return Ok(Reply::Return(TRUE));
    };
    let frame = pen_frame(ctx, api, &target)?;
    let brush = selected_brush(ctx, &target.dc)?;
    let mut outline = geometry.flattened.clone();
    if kind == 2 {
        outline.push(geometry.center);
    }
    if kind != 0 {
        if let Some(&first) = geometry.flattened.first() {
            outline.push(first);
        }
        if !matches!(brush, Brush::Hollow) {
            let rows = scan::polygon_rows(std::slice::from_ref(&outline), target.dc.attributes.polyfill == 2, 0..i64::from(target.pixels.layout().height()));
            fill_fixed_rows(ctx, api, &target, &rows, brush)?;
        }
    }
    if let Some(color) = frame {
        paint_fixed_polyline(ctx, &target, &outline, color)?;
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の Arc: 楕円の弧をペンで引く。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn arc(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, sx, sy, ex, ey): (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    draw_arc_shape(ctx, "Arc", dc, [left.0, top.0, right.0, bottom.0, sx.0, sy.0, ex.0, ey.0], 0)
}

/// GDI の ArcTo: 楕円の弧をペンで引き、現在の位置から弧の始点へ線を引いて、位置を弧の終点にする。
///
/// 接続線は径の点と楕円の交わりを最も近い整数へ丸めた点へ引く。線の真ん中ちょうどは
/// 通常の LineTo と反対側へ丸める。位置は終点の交わりを切り捨てた整数 (guest/gdiarc.golden)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn arc_to(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, sx, sy, ex, ey): (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    const API: &str = "ArcTo";
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let target0 = draw_target(ctx, API, dc.0)?;
    let Some(geometry) = directed_arc(&target0.dc, target0.dc.shift(API)?, [left.0, top.0, right.0, bottom.0, sx.0, sy.0, ex.0, ey.0]) else {
        return Ok(Reply::Return(TRUE));
    };
    if let Some(color) = pen_frame(ctx, API, &target0)? {
        let pos = target0.dc.attributes.position;
        let (px, py) = target0.dc.shift(API)?.point(pos[0], pos[1]);
        let mut line = vec![(px.saturating_mul(16), py.saturating_mul(16))];
        line.extend(geometry.flattened.iter().copied());
        paint_fixed_polyline(ctx, &target0, &line, color)?;
    }
    let end_fixed = if target0.dc.attributes.arc_direction == 2 { geometry.controls.first() } else { geometry.controls.last() };
    if let Some(&(xfix, yfix)) = end_fixed {
        let (x, y) = target0.dc.shift(API)?.logical(floor_div(xfix, 16), floor_div(yfix, 16));
        let logical = |place: i64| i32::try_from(place).map_err(|_| unsupported(API, Gdi32Case::PositionOutOfRange));
        let logical = [logical(x)?, logical(y)?];
        if let Some(current) = ctx.dll_mut().dc_state_mut(Hgdi(dc.0)) {
            current.attributes.position = logical;
        }
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の Chord: 楕円の弧と弦で囲んだ中を塗り、輪郭をペンで引く。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn chord(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, sx, sy, ex, ey): (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    draw_arc_shape(ctx, "Chord", dc, [left.0, top.0, right.0, bottom.0, sx.0, sy.0, ex.0, ey.0], 1)
}

/// GDI の Pie: 楕円の弧と中心への線で囲んだ中を塗り、輪郭をペンで引く。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn pie(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, sx, sy, ex, ey): (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    draw_arc_shape(ctx, "Pie", dc, [left.0, top.0, right.0, bottom.0, sx.0, sy.0, ex.0, ey.0], 2)
}

/// 領域やパスの走査で塗る画素の値。16 ビットの面で R2_NOTCOPYPEN だけ、GDI は 2 画素の
/// 上位側の色を 0 として混ぜるので、偶数 x ではブラシの反転、奇数 x では白になる
/// (kikizake lines の random-34 と rop4 probe で実測)。Rectangle の中の塗りには無い規則。
pub(super) const fn scan_fill_value(target: &Target, x: u32, pattern: u32, old: u32) -> u32 {
    let mode = target.dc.attributes.rop2;
    if mode == 4 && matches!(target.pixels.layout().depth(), Depth::Rgb555 | Depth::Rgb565) {
        return if x & 1 == 0 { !pattern } else { !0 };
    }
    rop2(mode, pattern, old)
}

/// 28.4 の走査で得た行の区間をブラシで塗る。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, &[(i64, Vec<(i64, i64)>)], Brush) -> Result<(), End>)]
pub(super) fn fill_fixed_rows(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, rows: &[(i64, Vec<(i64, i64)>)], brush: Brush) -> Result<(), End> {
    let Some(pat) = pattern(ctx.dll(), api, brush, target)? else { return Ok(()) };
    fill_fixed_rows_pattern(ctx, target, rows, &pat)
}

/// 28.4 の走査で得た行の区間を、用意済みの模様で塗る。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &[(i64, Vec<(i64, i64)>)], &Pattern) -> Result<(), End>)]
pub(super) fn fill_fixed_rows_pattern(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, rows: &[(i64, Vec<(i64, i64)>)], pat: &Pattern) -> Result<(), End> {
    for (y, spans) in rows {
        for (left, right) in spans {
            let area = Area { left: *left, top: *y, right: *right, bottom: y.checked_add(1).ok_or(state("図形の行"))? };
            fill_scanned(ctx, target, area, pat)?;
        }
    }
    Ok(())
}

/// 図形の走査で得た矩形を模様で塗る。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, Area, &Pattern) -> Result<(), End>)]
fn fill_scanned(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, area: Area, pat: &Pattern) -> Result<(), End> {
    for &part in target.clip.intersect(area).areas() {
        let pat = pat.laid(part, Reading::of_rop2(target.dc.attributes.rop2))?;
        paint(ctx, &target.pixels, part, |px, py, old| Ok(scan_fill_value(target, px, pat.at(px, py), old)))?;
    }
    Ok(())
}

/// 箱に入る図形を描いて TRUE。枠のペンがあれば閉じた折れ線 `line` の中を塗って枠を引き、無ければ領域 `inside` を塗る。
fn draw_figure(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc, corners: (Coord, Coord, Coord, Coord), inside: impl FnOnce(Area) -> Held, line: impl FnOnce([i64; 4]) -> Option<Vec<(i64, i64)>>) -> Result<Reply, End> {
    let (target, area) = match boxed(ctx, api, dc, corners, |_, target| Ok(Lay::Shift(target.dc.shift(api)?)))? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    let frame = pen_frame(ctx, api, &target)?;
    let brush = selected_brush(ctx, &target.dc)?;
    if frame.is_some() {
        if let Some(line) = line([area.left, area.top, area.right, area.bottom]) {
            fill_and_stroke_fixed(ctx, api, &target, &line, brush, frame)?;
        }
    } else if let Some(pat) = pattern(ctx.dll(), api, brush, &target)? {
        for &part in inside(area).points().areas() {
            fill_scanned(ctx, &target, part, &pat)?;
        }
    }
    Ok(Reply::Return(TRUE))
}

/// 28.4 の閉じた折れ線の中をブラシで塗り、輪郭をペンでなぞる。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, &[(i64, i64)], Brush, Option<u32>) -> Result<(), End>)]
pub(super) fn fill_and_stroke_fixed(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, line: &[(i64, i64)], brush: Brush, frame: Option<u32>) -> Result<(), End> {
    if !matches!(brush, Brush::Hollow) {
        let rows = scan::polygon_rows(std::slice::from_ref(&line), target.dc.attributes.polyfill == 2, 0..i64::from(target.pixels.layout().height()));
        fill_fixed_rows(ctx, api, target, &rows, brush)?;
    }
    if let Some(color) = frame {
        paint_fixed_polyline(ctx, target, line, color)?;
    }
    Ok(())
}

/// 28.4 の折れ線を化粧ペンでなぞる。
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
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn ellipse(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom): (Hdc, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    let line = |corners| arc::ellipse_frame(corners).map(|points| bezier::chain(&points));
    draw_figure(ctx, "Ellipse", dc, (left, top, right, bottom), round::elliptic, line)
}

/// GDI の RoundRect: 丸い角の矩形の中をブラシで塗り、枠をペンで引く。
///
/// 角は中点楕円の外側の弧、まっすぐな辺はその間を結ぶ (guest/gdiround.golden)。枠のペンが無ければ、中は
/// CreateRoundRectRgn の領域と同じ (guest/roundrgn.golden)。矩形の対角の二点はどの順でもよい。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Coord, Coord, Extent, Extent)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn round_rect(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, corner_w, corner_h): (Hdc, Coord, Coord, Coord, Coord, Extent, Extent)) -> Result<Reply, End> {
    if corner_w.0 == 0 || corner_h.0 == 0 {
        return rectangle(ctx, (dc, left, top, right, bottom));
    }
    let corner = (corner_w.0, corner_h.0);
    let line = |corners| {
        let mut line = arc::roundrect_geometry(arc::Reach::Framed, corners, corner);
        line.extend(line.first().copied());
        Some(line)
    };
    draw_figure(ctx, "RoundRect", dc, (left, top, right, bottom), |area| round::round_rect(area, corner), line)
}
