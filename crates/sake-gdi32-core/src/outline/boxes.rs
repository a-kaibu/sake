//! 箱に入る図形: `Rectangle`・`Ellipse`・`RoundRect` (guest/gdiline.golden・guest/gdicurve.golden・guest/gdiround.golden)。

use sake_raster::gdi::arc::{Reach, Turn};
use sake_raster::gdi::figure::Figure;
use sake_raster::gdi::plane::{Corners, Frame};
use sake_raster::gdi::round;
use sake_raster::geom::{Point, Size};
use sake_winapi::args::{Coord, Extent, Hdc};
use sake_winapi::step::{Answer, Halt};

use super::arcs::reach;
use super::sink::{Paper, Sink, sink};
use super::{figure_lay, Drawn, FALSE, Lay, TRUE, lay, on};
use crate::brushing::{Inside, fill_shape};
use crate::clipping::drawn;
use crate::dash::Phase;
use crate::drawing::{Drawing, selected_brush};
use crate::figures::box_interior;
use crate::ink::rectangle_nib;
use crate::stroke::{self, Mixing, Tracer, inside_rows, pen_draw, pen_frame, shape_frame};
use crate::surface::{Area, Held};
use crate::tools::Brush;

/// API の引数の並び (左・上・右・下) の、論理の対角の二点。
pub(super) const fn opposite(left: Coord, top: Coord, right: Coord, bottom: Coord) -> Corners {
    Corners(Point { x: left.0, y: top.0 }, Point { x: right.0, y: bottom.0 })
}

/// 対角の二点の装置の座標を囲む箱 (二点はどの順でもよい)。幅か高さが 0 なら `None`。
fn boxed(lay: Lay, Corners(from, to): Corners) -> Option<Area> {
    let [from, to] = [lay.point(from.x, from.y), lay.point(to.x, to.y)];
    let area = Area { left: from.x.min(to.x), top: from.y.min(to.y), right: from.x.max(to.x), bottom: from.y.max(to.y) };
    (area.left < area.right && area.top < area.bottom).then_some(area)
}

/// `Rectangle`: 枠をペンで、中をブラシで塗る。
///
/// 実機で測った規則 (guest/gdiline.golden): 逆転は正規化し、中は右と下の縁だけを除く。
///
/// # Errors
///
/// DC でないハンドル、測っていないペンとブラシと写像、描けない面。
pub fn rectangle(mut lent: Drawing<'_>, (dc, left, top, right, bottom): (Hdc, Coord, Coord, Coord, Coord)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(FALSE));
    }
    let corners = opposite(left, top, right, bottom);
    let sink = sink(lent.table, lent.bits, dc)?;
    match &sink {
        Sink::Path(tape) => {
            let figure = sink.plane()?.frame(corners, Reach::Framed, sink.turn()).map(|frame| Figure::rectangle(&frame));
            tape.record(lent.table, |path| path.add(figure))?;
        }
        Sink::Paper(paper) => draw_rectangle(&mut lent, paper, sink.turn(), corners)?,
    }
    Ok(Answer::new(TRUE))
}

/// 面 `paper` へ、論理の対角の二点 `corners` の矩形を描く。幅か高さが 0 なら枠も中も描かない (kikizake lines-32 の rect-both で測定)。
fn draw_rectangle(lent: &mut Drawing<'_>, paper: &Paper, turn: Turn, corners: Corners) -> Result<(), Halt> {
    let target = paper.target();
    let pen = pen_draw(lent.table, paper.dc(), target)?;
    let Some(area) = boxed(lay(paper, lent.bits, Drawn::Frame(&pen))?, corners) else { return Ok(()) };
    let Some(figure) = Frame::of_pixels(area, Reach::Framed, turn).map(|frame| Figure::rectangle(&frame)) else { return Ok(()) };
    if pen.style & 0xF == 6 && stroke::nib(target, &pen)?.is_some() {
        return on(lent.table, &mut lent.guest, paper, |board| board.insideframe_rectangle(area, &pen));
    }
    let mut frame = pen_frame(lent.table, paper.dc(), target)?;
    if let Some(Tracer { nib: Some(nib), pen }) = &mut frame
        && !pen.ext
    {
        *nib = rectangle_nib(pen.width, target.dc.attributes.miter().value());
    }
    if frame.as_ref().is_some_and(|frame| frame.nib.is_some()) {
        let rows = inside_rows(target, &figure);
        return on(lent.table, &mut lent.guest, paper, |board| board.enclose(frame.as_ref(), Phase::Framed, &[figure], &rows));
    }
    // 中は枠の内側だけ。PS_NULL では枠が無いので [l, r-1) × [t, b-1) まで広がる
    // (kikizake lines-32 の rect-nopen と random 系列で測定)。
    let brush = selected_brush(lent.table, &target.dc)?;
    let inner = box_interior(area, frame.is_some());
    if !matches!(brush, Brush::Hollow) {
        fill_shape(lent.table, &mut lent.guest, target, inner, brush).map_err(drawn)?;
    }
    if let Some(pen) = frame {
        // 枠は角を結ぶ閉じた折れ線。線の規則 (終点を含まない) で、角は辺の始点として一度ずつ灯り、
        // 破線の位相もこの順に進む (kikizake lines の dash-rect)。
        on(lent.table, &mut lent.guest, paper, |board| board.trace(&pen, Phase::Framed, &[figure]))?;
    }
    Ok(())
}

/// 箱に入る図形を描いて TRUE。枠のペンがあれば輪郭 `outline` の中を塗って枠を引き、無ければ領域 `inside` を塗る。
/// 記録の途中なら輪郭をパスへ足す。
fn draw_figure(mut lent: Drawing<'_>, dc: Hdc, corners: Corners, inside: impl FnOnce(Area) -> Held, outline: impl FnOnce(&Frame) -> Option<Figure>) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(FALSE));
    }
    let sink = sink(lent.table, lent.bits, dc)?;
    let Some(boxed_in) = sink.plane()?.frame(corners, reach(lent.table, &sink), sink.turn()) else { return Ok(Answer::new(TRUE)) };
    let figure = outline(&boxed_in);
    match &sink {
        Sink::Path(tape) => tape.record(lent.table, |path| path.add(figure))?,
        Sink::Paper(paper) => {
            let target = paper.target();
            let Some(area) = boxed(figure_lay(&target.dc, lent.bits)?, corners) else { return Ok(Answer::new(TRUE)) };
            let frame = shape_frame(lent.table, paper.dc(), target)?;
            let brush = selected_brush(lent.table, &target.dc)?;
            if frame.is_some() {
                if let Some(figure) = figure {
                    let rows = inside_rows(target, &figure);
                    on(lent.table, &mut lent.guest, paper, |board| board.enclose(frame.as_ref(), Phase::Afresh, &[figure], &rows))?;
                }
            } else if let Some(pat) = Inside::of(lent.table, brush, target).map_err(drawn)? {
                on(lent.table, &mut lent.guest, paper, |board| inside(area).points().areas().iter().try_for_each(|&part| board.fill_scanned(part, &pat, Mixing::Alone)))?;
            }
        }
    }
    Ok(Answer::new(TRUE))
}

/// `Ellipse`: 楕円の中をブラシで塗り、枠をペンで引く。
///
/// 実機で測った規則 (guest/gdicurve.golden と kikizake の GDI.SHAPE.ELLIPSEPEN):
/// - ペンがあるとき、楕円はパスの Ellipse と同じ 4 つの 3 次ベジェ (28.4) で、
///   HFD に平坦化した折れ線を grid intersect quantization の化粧線でなぞる。
/// - ブラシもあるとき、先に平坦化した形を 28.4 の走査で塗り、その輪郭をペンでなぞる。
/// - `PS_NULL` では中だけを塗る。その中は `CreateEllipticRgn` と同じ行の区間。
/// - DC が NULL なら FALSE。幅か高さが 0 でも TRUE。
///
/// # Errors
///
/// DC でないハンドル、測っていないペンとブラシ、描けない面。
pub fn ellipse(lent: Drawing<'_>, (dc, left, top, right, bottom): (Hdc, Coord, Coord, Coord, Coord)) -> Result<Answer, Halt> {
    draw_figure(lent, dc, opposite(left, top, right, bottom), round::elliptic, Figure::ellipse)
}

/// `RoundRect`: 丸い角の矩形の中をブラシで塗り、枠をペンで引く。
///
/// 角は中点楕円の外側の弧、まっすぐな辺はその間を結ぶ (guest/gdiround.golden)。枠のペンが無ければ、中は
/// `CreateRoundRectRgn` の領域と同じ (guest/roundrgn.golden)。矩形の対角の二点はどの順でもよい。
///
/// # Errors
///
/// DC でないハンドル、測っていないペンとブラシ、描けない面。
pub fn round_rect(lent: Drawing<'_>, (dc, left, top, right, bottom, corner_w, corner_h): (Hdc, Coord, Coord, Coord, Coord, Extent, Extent)) -> Result<Answer, Halt> {
    if corner_w.0 == 0 || corner_h.0 == 0 {
        return rectangle(lent, (dc, left, top, right, bottom));
    }
    let corner = Size { width: corner_w.0, height: corner_h.0 };
    draw_figure(lent, dc, opposite(left, top, right, bottom), |area| round::round_rect(area, corner), |frame| Figure::round_rect(frame, corner))
}
