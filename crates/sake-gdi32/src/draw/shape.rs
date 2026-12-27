//! 図形: Rectangle・Arc・ArcTo・AngleArc・Chord・Pie・Ellipse・RoundRect (28.4 の固定小数点の走査)。
use sake_gdi32_core::ink::{Inked, rectangle_nib, rop2};
use sake::win::args::{Coord, Extent, Hdc, Number};
use super::*;
use crate::mapping::Lay;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::Gdi;
use sake_gdi32_core::dash::Phase;
use sake_raster::gdi::arc::{Reach, Turn};
use sake_raster::geom::{Point, Size};
use sake_raster::gdi::figure::{Between, Figure, Segment, Slice, Sweep};
use sake_raster::gdi::plane::{Corners, Frame};

/// API の引数の並び (左・上・右・下) の、論理の対角の二点。
const fn opposite(left: Coord, top: Coord, right: Coord, bottom: Coord) -> Corners {
    Corners(Point { x: left.0, y: top.0 }, Point { x: right.0, y: bottom.0 })
}

/// 対角の二点の装置の座標を囲む箱 (二点はどの順でもよい)。幅か高さが 0 なら `None`。
fn boxed(lay: Lay, Corners(from, to): Corners) -> Option<Area> {
    let [from, to] = [lay.point(from.x, from.y), lay.point(to.x, to.y)];
    let area = Area { left: from.x.min(to.x), top: from.y.min(to.y), right: from.x.max(to.x), bottom: from.y.max(to.y) };
    (area.left < area.right && area.top < area.bottom).then_some(area)
}

/// GDI の Rectangle: 枠をペンで、中をブラシで塗る。
///
/// 実機で測った規則 (guest/gdiline.golden): 逆転は正規化し、中は右と下の縁だけを除く。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
pub(crate) fn rectangle(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom): (Hdc, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    const API: &str = "Rectangle";
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let corners = opposite(left, top, right, bottom);
    let sink = sink(ctx, API, dc)?;
    match &sink {
        Sink::Path(tape) => {
            let figure = sink.plane(API)?.frame(corners, Reach::Framed, sink.turn()).map(|frame| Figure::rectangle(&frame));
            tape.record(ctx, |path| path.add(figure))?;
        }
        Sink::Canvas(canvas) => draw_rectangle(ctx, canvas, sink.turn(), corners)?,
    }
    Ok(Reply::Return(TRUE))
}

/// 面 `canvas` へ、論理の対角の二点 `corners` の矩形を描く。幅か高さが 0 なら枠も中も描かない (kikizake lines-32 の rect-both で測定)。
///
/// # 契約
/// - 拒む: [`lay`]・[`pen_frame`]・[`enclose`]・[`fill_shape`] の拒むもの
/// - 後: 中をブラシで塗り、枠をペンで引く @test(sake::guests gdiline::the_default_host_matches_windows) @test(sake::guests mapdraw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の画素を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Canvas, Turn, Corners) -> Result<(), End>)]
fn draw_rectangle(ctx: &mut Ctx<'_, '_, Gdi>, canvas: &Canvas, turn: Turn, corners: Corners) -> Result<(), End> {
    const API: &str = "Rectangle";
    let pen = pen_draw(ctx, API, canvas)?;
    let Some(area) = boxed(lay(ctx, API, canvas.target(), Drawn::Frame(&pen))?, corners) else { return Ok(()) };
    let Some(figure) = Frame::of_pixels(area, Reach::Framed, turn).map(|frame| Figure::rectangle(&frame)) else { return Ok(()) };
    let target = canvas.target();
    if pen.style & 0xF == 6 && nib(API, target, &pen)?.is_some() {
        draw_insideframe_rectangle(ctx, API, target, area, &pen)?;
        return Ok(());
    }
    let mut frame = pen_frame(ctx, API, canvas)?;
    if let Some(Tracer { nib: Some(nib), pen }) = &mut frame
        && !pen.ext
    {
        *nib = rectangle_nib(pen.width, target.dc.attributes.miter().value());
    }
    if frame.as_ref().is_some_and(|frame| frame.nib.is_some()) {
        let rows = inside_rows(target, &figure);
        enclose(ctx, API, canvas, frame.as_ref(), Phase::Framed, &[figure], &rows)?;
        return Ok(());
    }
    // 中は枠の内側だけ。PS_NULL では枠が無いので [l, r-1) × [t, b-1) まで広がる
    // (kikizake lines-32 の rect-nopen と random 系列で測定)。
    let brush = selected_brush(ctx, &target.dc)?;
    let inset = i64::from(frame.is_some());
    let inner = Area { left: area.left.saturating_add(inset), top: area.top.saturating_add(inset), right: area.right.saturating_sub(1), bottom: area.bottom.saturating_sub(1) };
    if !matches!(brush, Brush::Hollow) {
        fill_shape(ctx, API, target, inner, brush)?;
    }
    if let Some(pen) = frame {
        // 枠は角を結ぶ閉じた折れ線。線の規則 (終点を含まない) で、角は辺の始点として一度ずつ灯り、
        // 破線の位相もこの順に進む (kikizake lines の dash-rect)。
        trace(ctx, API, canvas, &pen, Phase::Framed, &[figure])?;
    }
    Ok(())
}

/// 選んだペンでの図形の箱の取り方。ペンが無ければ、記録の途中でも枠を引かない図形の箱から作る (guest/pathfill.golden の unframed)。
fn reach(ctx: &Ctx<'_, '_, Gdi>, sink: &Sink) -> Reach {
    if ctx.dll().pen_on(sink.dc()).is_some_and(|pen| pen.style != 5) { Reach::Framed } else { Reach::Filled }
}

/// 図形の行き先と、外接の矩形・始点・終点 (論理の座標) の弧の輪郭。DC が NULL なら FALSE、矩形の幅か高さが 0 画素なら何もせず TRUE が図形の答え。
fn arc_figure(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc, [left, top, right, bottom, sx, sy, ex, ey]: [Coord; 8], slice: Slice) -> Result<Result<(Sink, Figure), Reply>, End> {
    if dc.0 == 0 {
        return Ok(Err(Reply::Return(FALSE)));
    }
    let sink = sink(ctx, api, dc)?;
    let frame = sink.plane(api)?.frame(opposite(left, top, right, bottom), reach(ctx, &sink), sink.turn());
    let figure = frame.and_then(|frame| Figure::arc(&frame, Between { start: Point { x: sx.0, y: sy.0 }, end: Point { x: ex.0, y: ey.0 } }, slice));
    Ok(figure.map(|figure| (sink, figure)).ok_or(Reply::Return(TRUE)))
}

/// Arc・Chord・Pie の共通部。
///
/// # 契約
/// - 拒む: DC でない、[`shape_frame`] の拒むペン、帯を読み書きできなければ `End`
/// - 後: 弧・弦・扇を描いて TRUE。記録の途中ならパスへ足して TRUE。NULL の DC なら FALSE @test(sake::guests gdiarc::the_default_host_matches_windows) @test(sake::guests gdipath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hdc, [Coord; 8], Slice) -> Result<Reply, End>)]
fn draw_arc_shape(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc, corners: [Coord; 8], slice: Slice) -> Result<Reply, End> {
    let (sink, figure) = match arc_figure(ctx, api, dc, corners, slice)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    match &sink {
        Sink::Path(tape) => tape.record(ctx, |path| path.add(Some(figure)))?,
        Sink::Canvas(canvas) => {
            let frame = shape_frame(ctx, api, canvas)?;
            if figure.closed {
                let rows = inside_rows(canvas.target(), &figure);
                enclose(ctx, api, canvas, frame.as_ref(), Phase::Framed, &[figure], &rows)?;
            } else if let Some(pen) = frame {
                trace(ctx, api, canvas, &pen, Phase::Framed, &[figure])?;
            }
        }
    }
    Ok(Reply::Return(TRUE))
}

/// GDI の Arc: 楕円の弧をペンで引く。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
pub(crate) fn arc(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, sx, sy, ex, ey): (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    draw_arc_shape(ctx, "Arc", dc, [left, top, right, bottom, sx, sy, ex, ey], Slice::Arc)
}

/// GDI の ArcTo: 楕円の弧をペンで引き、現在の位置から弧の始点へ線を引いて、位置を弧の終点にする。
///
/// 接続線は径の点と楕円の交わりを最も近い整数へ丸めた点へ引く。線の真ん中ちょうどは
/// 通常の LineTo と反対側へ丸める。位置は終点の交わりを切り捨てた整数 (guest/gdiarc.golden) だが、続く線は切り捨てる前の点から引く (guest/gdipath.golden)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
pub(crate) fn arc_to(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, sx, sy, ex, ey): (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    const API: &str = "ArcTo";
    let (sink, figure) = match arc_figure(ctx, API, dc, [left, top, right, bottom, sx, sy, ex, ey], Slice::Arc)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    follow(ctx, API, dc, &sink, figure)?;
    Ok(Reply::Return(TRUE))
}

/// 今の位置から弧 `figure` の始まりへの線と弧を引き、弧の終わりを位置にする (ArcTo と AngleArc)。
///
/// # 契約
/// - 前: `sink` は DC `dc` の行き先
/// - 拒む: [`Sink::position`]・[`shape_frame`]・[`trace`] の拒むもの
/// - 後: 破線の位相は前の線に続く @test(sake::guests gdiarc::the_default_host_matches_windows) @test(sake::guests anglearc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 線の途中まで書いたところで止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hdc, &Sink, Figure) -> Result<(), End>)]
fn follow(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc, sink: &Sink, figure: Figure) -> Result<(), End> {
    let from = sink.position(api)?;
    let landed = figure.end();
    match sink {
        Sink::Path(tape) => tape.extend(ctx, from, std::iter::once(Segment::Line(figure.start)).chain(figure.segments))?,
        Sink::Canvas(canvas) => {
            if let Some(pen) = shape_frame(ctx, api, canvas)? {
                let line = Figure { start: from, segments: std::iter::once(Segment::Line(figure.start)).chain(figure.segments).collect(), closed: false };
                trace(ctx, api, canvas, &pen, Phase::Onward, &[line])?;
            }
        }
    }
    ctx.dll_mut().dc_state_mut(Hgdi(dc.0)).ok_or(state("DC が無い"))?.place.land(landed);
    Ok(())
}

/// GDI の AngleArc: 今の位置から円の弧の始まりへの線と、中心 `(x, y)`・半径 `radius` の円の `start` 度から `sweep` 度の弧を引き、弧の終わりを位置にする。
///
/// 半径は符号つきで読み、負か、円の端が 32 ビットに入らなければ ERROR_INVALID_PARAMETER で FALSE。向きは `sweep` の符号だけで決まり、SetArcDirection は効かない (kikizake の GDI.PATH.ANGLEARC)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Number, f32, f32)) -> Result<Reply, End>)]
pub(crate) fn angle_arc(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, radius, start, sweep): (Hdc, Coord, Coord, Number, f32, f32)) -> Result<Reply, End> {
    const API: &str = "AngleArc";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    let sink = sink(ctx, API, dc)?;
    let radius = i64::from(radius.0.cast_signed());
    if radius < 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let Some(figure) = Figure::angle_arc(&sink.plane(API)?, Point { x: x.0, y: y.0 }, radius, Sweep { start, by: sweep }) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    if let Sink::Canvas(canvas) = &sink {
        let center = canvas.target().dc.shift(API)?.point(x.0, y.0);
        let edges = [center.x.saturating_sub(radius), center.x.saturating_add(radius), center.y.saturating_sub(radius), center.y.saturating_add(radius)];
        if edges.iter().any(|edge| i32::try_from(edge.saturating_mul(16)).is_err()) {
            return Err(unsupported(API, Gdi32Case::WrappedArc));
        }
    }
    follow(ctx, API, dc, &sink, figure)?;
    Ok(Reply::Return(TRUE))
}

/// GDI の Chord: 楕円の弧と弦で囲んだ中を塗り、輪郭をペンで引く。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
pub(crate) fn chord(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, sx, sy, ex, ey): (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    draw_arc_shape(ctx, "Chord", dc, [left, top, right, bottom, sx, sy, ex, ey], Slice::Chord)
}

/// GDI の Pie: 楕円の弧と中心への線で囲んだ中を塗り、輪郭をペンで引く。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End>)]
pub(crate) fn pie(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, sx, sy, ex, ey): (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    draw_arc_shape(ctx, "Pie", dc, [left, top, right, bottom, sx, sy, ex, ey], Slice::Pie)
}

/// 走査で塗る画素に、混ぜ方 (SetROP2) をどう当てるか。
#[derive(Clone, Copy)]
pub(super) enum Mixing {
    /// ブラシかペンの一方だけで塗る。[`halved`] の規則が当たる。
    Alone,
    /// 太いペンとブラシを一つの描画で塗る。どの画素も [`rop2`] の値になる
    /// (widenblend プローブの 16 ビットの面で実測)。
    Together,
}

/// 領域やパスの走査で塗る画素の値。16 ビットの面で R2_NOTCOPYPEN だけ、GDI は 2 画素の
/// 上位側の色を 0 として混ぜるので、偶数 x ではブラシの反転、奇数 x では白になる
/// (kikizake lines の random-34 と rop4 probe で実測)。Rectangle の中の塗りには無い規則。
pub(super) const fn halved(target: &Target, x: u32, pattern: u32, old: u32) -> u32 {
    let mode = target.dc.attributes.rop2();
    if mode == 4 && matches!(target.pixels.layout().depth(), Depth::Rgb555 | Depth::Rgb565) {
        return if x & 1 == 0 { !pattern } else { !0 };
    }
    rop2(mode, Inked { pen: pattern, below: old })
}

/// 輪郭 `figure` で囲んだ中の、DC の塗り方の行ごとの区間。
fn inside_rows(target: &Target, figure: &Figure) -> Rows {
    scan::polygon_rows(&[figure.outline()], target.dc.attributes.polyfill() == 2, 0..i64::from(target.pixels.layout().height()))
}

/// 28.4 の走査で得た行の区間を、用意済みの模様で塗る。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &[(i64, Vec<(i64, i64)>)], &Pattern, Mixing) -> Result<(), End>)]
pub(super) fn fill_fixed_rows_pattern(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, rows: &[(i64, Vec<(i64, i64)>)], pat: &Pattern, mixing: Mixing) -> Result<(), End> {
    for (y, spans) in rows {
        for (left, right) in spans {
            let area = Area { left: *left, top: *y, right: *right, bottom: y.checked_add(1).ok_or(state("図形の行"))? };
            fill_scanned(ctx, target, area, pat, mixing)?;
        }
    }
    Ok(())
}

/// 図形の走査で得た矩形を模様で塗る。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, Area, &Pattern, Mixing) -> Result<(), End>)]
fn fill_scanned(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, area: Area, pat: &Pattern, mixing: Mixing) -> Result<(), End> {
    for &part in target.clip.intersect(area).areas() {
        let pat = pat.laid(part, Reading::of_rop2(target.dc.attributes.rop2()))?;
        paint(ctx, &target.pixels, part, |px, py, old| {
            let value = pat.at(px, py);
            Ok(match mixing {
                Mixing::Alone => halved(target, px, value, old),
                Mixing::Together => rop2(target.dc.attributes.rop2(), Inked { pen: value, below: old }),
            })
        })?;
    }
    Ok(())
}

/// 箱に入る図形を描いて TRUE。枠のペンがあれば輪郭 `outline` の中を塗って枠を引き、無ければ領域 `inside` を塗る。
/// 記録の途中なら輪郭をパスへ足す。
fn draw_figure(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc, (left, top, right, bottom): (Coord, Coord, Coord, Coord), inside: impl FnOnce(Area) -> Held, outline: impl FnOnce(&Frame) -> Option<Figure>) -> Result<Reply, End> {
    if dc.0 == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let corners = opposite(left, top, right, bottom);
    let sink = sink(ctx, api, dc)?;
    let Some(boxed_in) = sink.plane(api)?.frame(corners, reach(ctx, &sink), sink.turn()) else { return Ok(Reply::Return(TRUE)) };
    let figure = outline(&boxed_in);
    match &sink {
        Sink::Path(tape) => tape.record(ctx, |path| path.add(figure))?,
        Sink::Canvas(canvas) => {
            let Some(area) = boxed(Lay::Shift(canvas.target().dc.shift(api)?), corners) else { return Ok(Reply::Return(TRUE)) };
            let target = canvas.target();
            let frame = shape_frame(ctx, api, canvas)?;
            let brush = selected_brush(ctx, &target.dc)?;
            if frame.is_some() {
                if let Some(figure) = figure {
                    let rows = inside_rows(target, &figure);
                    enclose(ctx, api, canvas, frame.as_ref(), Phase::Afresh, &[figure], &rows)?;
                }
            } else if let Some(pat) = pattern(ctx.dll(), api, brush, target)? {
                for &part in inside(area).points().areas() {
                    fill_scanned(ctx, target, part, &pat, Mixing::Alone)?;
                }
            }
        }
    }
    Ok(Reply::Return(TRUE))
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
pub(crate) fn ellipse(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom): (Hdc, Coord, Coord, Coord, Coord)) -> Result<Reply, End> {
    draw_figure(ctx, "Ellipse", dc, (left, top, right, bottom), round::elliptic, Figure::ellipse)
}

/// GDI の RoundRect: 丸い角の矩形の中をブラシで塗り、枠をペンで引く。
///
/// 角は中点楕円の外側の弧、まっすぐな辺はその間を結ぶ (guest/gdiround.golden)。枠のペンが無ければ、中は
/// CreateRoundRectRgn の領域と同じ (guest/roundrgn.golden)。矩形の対角の二点はどの順でもよい。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Coord, Coord, Extent, Extent)) -> Result<Reply, End>)]
pub(crate) fn round_rect(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom, corner_w, corner_h): (Hdc, Coord, Coord, Coord, Coord, Extent, Extent)) -> Result<Reply, End> {
    if corner_w.0 == 0 || corner_h.0 == 0 {
        return rectangle(ctx, (dc, left, top, right, bottom));
    }
    let corner = Size { width: corner_w.0, height: corner_h.0 };
    draw_figure(ctx, "RoundRect", dc, (left, top, right, bottom), |area| round::round_rect(area, corner), |frame| Figure::round_rect(frame, corner))
}
