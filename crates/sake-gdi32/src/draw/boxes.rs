//! Rectangle: 対角の二点の箱の中をブラシで塗り、枠をペンで引く。

use sake_gdi32_core::dash::Phase;
use sake_gdi32_core::ink::rectangle_nib;
use sake::win::args::{Coord, Hdc};
use sake::win::ctx::Ctx;
use sake_raster::gdi::arc::{Reach, Turn};
use sake_raster::gdi::figure::Figure;
use sake_raster::gdi::plane::{Corners, Frame};
use super::*;
use super::shape::{boxed, opposite};
use sake_gdi32_core::stroke::{self, inside_rows};
use crate::Gdi;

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
    if pen.style & 0xF == 6 && stroke::nib(target, &pen).map_err(|halt| stopped(API, halt))?.is_some() {
        return drawing(ctx, API, canvas, |board| board.insideframe_rectangle(area, &pen));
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
