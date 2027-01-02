//! 弧: `Arc`・`ArcTo`・`AngleArc`・`Chord`・`Pie` (28.4 の固定小数点の走査、guest/gdiarc.golden)。

use sake_raster::gdi::wide::Diameter;
use sake_raster::gdi::arc::Reach;
use sake_raster::gdi::figure::{Between, Figure, Segment, Slice, Sweep};
use sake_raster::geom::Point;
use sake_winapi::args::{Coord, Hdc, Number, SingleBits};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::boxes::opposite;
use super::sink::{Sink, sink};
use super::{FALSE, TRUE, broken, on, refused};
use crate::cases::Gdi32Case;
use crate::clipping::Table;
use crate::dash::Phase;
use crate::dc::Hgdi;
use crate::drawing::{Drawing, device_point};
use crate::figures::{arc_fits, device_position};
use crate::stroke::{inside_diameter, inside_rows, pen_frame, shape_frame};

/// 選んだペンでの図形の箱の取り方。ペンが無ければ、記録の途中でも枠を引かない図形の箱から作る (guest/pathfill.golden の unframed)。
pub(super) fn reach(table: &dyn Table, sink: &Sink) -> Reach {
    if table.pen_on(sink.dc()).is_some_and(|pen| pen.style != 5) { Reach::Framed } else { Reach::Filled }
}

/// 図形の行き先と、外接の矩形・始点・終点 (論理の座標) の弧の輪郭。DC が NULL なら FALSE、矩形の幅か高さが 0 画素なら何もせず TRUE が図形の答え。
fn arc_figure(lent: &Drawing<'_>, dc: Hdc, [left, top, right, bottom, sx, sy, ex, ey]: [Coord; 8], slice: Slice) -> Result<Result<(Sink, Arced), Answer>, Halt> {
    if dc.0 == 0 {
        return Ok(Err(Answer::new(FALSE)));
    }
    let sink = sink(lent.table, lent.bits, dc)?;
    let frame = sink.plane()?.frame(opposite(left, top, right, bottom), reach(lent.table, &sink), sink.turn());
    let between = Between { start: Point { x: sx.0, y: sy.0 }, end: Point { x: ex.0, y: ey.0 } };
    let found = frame.and_then(|frame| Some(Arced { figure: Figure::arc(&frame, between, slice)?, between }));
    Ok(found.map(|arced| (sink, arced)).ok_or(Answer::new(TRUE)))
}

/// 弧の図形と、それを作った箱と径の点。
struct Arced {
    /// 弧の両端を決める点。
    between: Between,
    /// 箱の弧の輪郭。
    figure: Figure,
}

/// 直径 `pen` の PS_INSIDEFRAME のペンで引く、`sink` の上の弧の輪郭。
fn arced_within(table: &dyn Table, sink: &Sink, pen: Diameter, [left, top, right, bottom, ..]: [Coord; 8], between: Between, slice: Slice) -> Result<Figure, Halt> {
    let exact = sink.inside_plane()?.frame(opposite(left, top, right, bottom), reach(table, sink), sink.turn());
    exact.and_then(|exact| exact.inside(pen)).and_then(|inner| Figure::arc(&inner, between, slice)).ok_or(refused(Gdi32Case::InsideFrameShape))
}

/// `Arc`・`Chord`・`Pie` の共通部。描いて TRUE。記録の途中ならパスへ足して TRUE。
fn draw_arc_shape(mut lent: Drawing<'_>, dc: Hdc, corners: [Coord; 8], slice: Slice) -> Result<Answer, Halt> {
    let (sink, Arced { between, figure }) = match arc_figure(&lent, dc, corners, slice)? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    match &sink {
        Sink::Path(tape) => {
            let figure = match tape.inside_pen(lent.table)? {
                Some(pen) => arced_within(lent.table, &sink, pen, corners, between, slice)?,
                None => figure,
            };
            tape.record(lent.table, |path| path.add(Some(figure)))?;
        }
        Sink::Paper(paper) => {
            let frame = pen_frame(lent.table, paper.dc(), paper.target())?;
            let figure = match inside_diameter(frame.as_ref().map(|frame| &frame.pen))? {
                Some(pen) => arced_within(lent.table, &sink, pen, corners, between, slice)?,
                None => figure,
            };
            if figure.closed {
                let rows = inside_rows(paper.target(), &figure);
                on(lent.table, &mut lent.guest, paper, |board| board.enclose(frame.as_ref(), Phase::Framed, &[figure], &rows))?;
            } else if let Some(pen) = frame {
                on(lent.table, &mut lent.guest, paper, |board| board.trace(&pen, Phase::Framed, &[figure]))?;
            }
        }
    }
    Ok(Answer::new(TRUE))
}

/// 対角の二点と始点・終点の座標。
type ArcArgs = (Hdc, Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord);

/// `Arc`: 楕円の弧をペンで引く。
///
/// # Errors
///
/// DC でないハンドル、測っていないペン、描けない面。
pub fn arc(lent: Drawing<'_>, (dc, left, top, right, bottom, sx, sy, ex, ey): ArcArgs) -> Result<Answer, Halt> {
    draw_arc_shape(lent, dc, [left, top, right, bottom, sx, sy, ex, ey], Slice::Arc)
}

/// `Chord`: 楕円の弧と弦で囲んだ中を塗り、輪郭をペンで引く。
///
/// # Errors
///
/// DC でないハンドル、測っていないペン、描けない面。
pub fn chord(lent: Drawing<'_>, (dc, left, top, right, bottom, sx, sy, ex, ey): ArcArgs) -> Result<Answer, Halt> {
    draw_arc_shape(lent, dc, [left, top, right, bottom, sx, sy, ex, ey], Slice::Chord)
}

/// `Pie`: 楕円の弧と中心への線で囲んだ中を塗り、輪郭をペンで引く。
///
/// # Errors
///
/// DC でないハンドル、測っていないペン、描けない面。
pub fn pie(lent: Drawing<'_>, (dc, left, top, right, bottom, sx, sy, ex, ey): ArcArgs) -> Result<Answer, Halt> {
    draw_arc_shape(lent, dc, [left, top, right, bottom, sx, sy, ex, ey], Slice::Pie)
}

/// 今の位置から弧 `figure` の始まりへの線と弧を引き、弧の終わりを位置にする (`ArcTo` と `AngleArc`)。破線の位相は前の線に続く。
fn follow(lent: &mut Drawing<'_>, dc: Hdc, sink: &Sink, figure: Figure) -> Result<(), Halt> {
    if sink.dc().place().closed_then_remapped() {
        return Err(refused(Gdi32Case::ArcAfterRemappedClosedFigure));
    }
    let from = sink.position()?;
    let landed = figure.end();
    // 弧の終わりは描く先の座標なので、DC の装置の座標に戻して覚える。
    let by = match sink {
        Sink::Path(_) => sake_geom::Point { x: 0, y: 0 },
        Sink::Paper(paper) => paper.target().by,
    };
    let segments = std::iter::once(Segment::Line(figure.start)).chain(figure.segments);
    match sink {
        Sink::Path(tape) => tape.extend(lent.table, from, segments)?,
        Sink::Paper(paper) => {
            if let Some(pen) = shape_frame(lent.table, paper.dc(), paper.target())? {
                let line = Figure { start: from, segments: segments.collect(), closed: false };
                on(lent.table, &mut lent.guest, paper, |board| board.trace(&pen, Phase::Onward, &[line]))?;
            }
        }
    }
    lent.table.dc_mut(Hgdi(dc.0)).ok_or(broken("DC が無い"))?.land(device_position(landed, by));
    Ok(())
}

/// `ArcTo`: 楕円の弧をペンで引き、現在の位置から弧の始点へ線を引いて、位置を弧の終点にする。
///
/// 接続線は径の点と楕円の交わりを最も近い整数へ丸めた点へ引く。線の真ん中ちょうどは通常の `LineTo` と反対側へ丸める。位置は終点の
/// 交わりを切り捨てた整数 (guest/gdiarc.golden) だが、続く線は切り捨てる前の点から引く (guest/gdipath.golden)。
///
/// # Errors
///
/// DC でないハンドル、測っていないペン、描けない面。
pub fn arc_to(mut lent: Drawing<'_>, (dc, left, top, right, bottom, sx, sy, ex, ey): ArcArgs) -> Result<Answer, Halt> {
    let (sink, Arced { figure, .. }) = match arc_figure(&lent, dc, [left, top, right, bottom, sx, sy, ex, ey], Slice::Arc)? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    follow(&mut lent, dc, &sink, figure)?;
    Ok(Answer::new(TRUE))
}

/// `AngleArc`: 今の位置から円の弧の始まりへの線と、中心 `(x, y)`・半径 `radius` の円の `start` 度から `sweep` 度の弧を引き、弧の終わりを位置にする。
///
/// 半径は符号つきで読み、負か、円の端が 32 ビットに入らなければ `ERROR_INVALID_PARAMETER` で FALSE。向きは `sweep` の符号だけで
/// 決まり、`SetArcDirection` は効かない (kikizake の GDI.PATH.ANGLEARC)。
///
/// # Errors
///
/// DC でないハンドル、測っていないペン、描けない面、32 ビットで折り返す弧。
pub fn angle_arc(mut lent: Drawing<'_>, (dc, x, y, radius, start, sweep): (Hdc, Coord, Coord, Number, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE));
    }
    let sink = sink(lent.table, lent.bits, dc)?;
    let radius = i64::from(radius.0.cast_signed());
    let invalid = Answer::fail(WinError::INVALID_PARAMETER, FALSE);
    if radius < 0 {
        return Ok(invalid);
    }
    let Some(figure) = Figure::angle_arc(&sink.plane()?, Point { x: x.0, y: y.0 }, radius, Sweep { start: f32::from_bits(start.0), by: f32::from_bits(sweep.0) }) else { return Ok(invalid) };
    if let Sink::Paper(paper) = &sink {
        let center = device_point(paper.target(), x.0, y.0)?;
        if !arc_fits(center, radius) {
            return Err(refused(Gdi32Case::WrappedArc));
        }
    }
    follow(&mut lent, dc, &sink, figure)?;
    Ok(Answer::new(TRUE))
}
