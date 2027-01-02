//! 線: `LineTo`・`Polyline`・`PolylineTo`・`PolyPolyline` (guest/gdiline.golden)。

use sake_raster::division::floor_div;
use sake_raster::gdi::figure::{Figure, Segment, Spot, whole};
use sake_raster::gdi::map::Bits;
use sake_raster::geom::Point;
use sake_winapi::args::{Coord, DataLength, Hdc, Number, RecordableDc};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::sink::{Paper, Sink, sink};
use super::world::worldly;
use super::{Drawn, FALSE, Lay, TRUE, broken, lay, logical_points, on, placed, reach_point, readable_spots, refused, spots};
use crate::cases::Gdi32Case;
use crate::clipping::Table;
use crate::dash::Phase;
use crate::dc::Hgdi;
use crate::drawing::Drawing;
use crate::figures::count_bytes;
use crate::paint::Points;
use crate::placement::Start;
use crate::state::DcState;
use crate::stroke::{self, PenDraw, Tracer, pen_draw};

/// メタファイルの DC へ線を記録できる表。
pub trait Recorder: Table {
    /// DC `dc` がメタファイルの DC なら `to` への線を記録して真。
    fn record_line_to(&mut self, dc: Hgdi, to: Point<i32>) -> bool;
}

/// `LineTo` の引数のほかに借りるもの。
pub struct Recording<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Recorder,
    /// 画素を置くゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだプログラムの幅。
    pub bits: Bits,
}

/// `LineTo` が始める装置の点: DC の今の位置 ([`placed`])。ただし `ArcTo` の後の 1 画素の実線は、弧の終わりの点を切り捨てた画素。
fn started(dc: &DcState, pen: &PenDraw, lay: &Lay) -> Spot {
    match dc.place().start() {
        Start::Device((x, y)) if pen.thin_solid() => whole(Point { x: floor_div(x, 16), y: floor_div(y, 16) }),
        Start::Closed { logical: [x, y], .. } if pen.thin_solid() => whole(lay.point(x, y)),
        Start::Device(_) | Start::Logical(_) | Start::Closed { .. } => placed(dc, lay),
    }
}

/// 隣り合う点をペンで結ぶ。各セグメントは終点を含まない。太いペンは一つの折れ線の輪郭を塗る。
fn connect(table: &mut dyn Table, guest: &mut Guest<'_>, paper: &Paper, (pen, phase): (PenDraw, Phase), spots: &[Spot]) -> Result<(), Halt> {
    let line = Figure::polyline(spots, false).ok_or(broken("点の列"))?;
    let nib = if pen.null() { None } else { stroke::nib(paper.target(), &pen)? };
    on(table, guest, paper, |board| board.trace(&Tracer { pen, nib }, phase, &[line]))
}

/// `LineTo`: 現在の位置から線を引いて位置を終点にする。
///
/// 実機で測った規則 (guest/gdiline.golden):
/// - 終点の画素は含まない。水平・垂直・斜めとも。位置は終点に移る。
/// - 浅い線は主な方向に 1 ずつ進め、従う方向は絶対の座標で真ん中ちょうどを下に丸める。
/// - DC が NULL なら FALSE。
/// - 位置が弧の終わりなら、1 画素の実線はその点を切り捨てた画素から、他のペンはその点そのものから引く (guest/gdipath.golden の cw・lands)。
///
/// # Errors
///
/// DC でないハンドル、測っていないペンか写像、線を引けない面。
pub fn line_to(mut lent: Recording<'_>, (dc, x, y): (RecordableDc, Coord, Coord)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(FALSE));
    }
    let handle = Hgdi(dc.0);
    let to = Point { x: x.0, y: y.0 };
    if lent.table.record_line_to(handle, to) {
        return Ok(Answer::new(TRUE));
    }
    let sink = sink(lent.table, lent.bits, Hdc(dc.0))?;
    match &sink {
        Sink::Path(tape) => {
            let (from, to) = (sink.position()?, sink.plane()?.spot(to));
            tape.extend(lent.table, from, [Segment::Line(to)])?;
        }
        Sink::Paper(paper) => {
            if let Some(world) = worldly(lent.table, paper, lent.bits)? {
                let from = sink.position_by(|| Ok(world.plane))?;
                connect(lent.table, &mut lent.guest, paper, (world.pen, Phase::Onward), &[world.line_end(from), world.line_end(world.plane.spot(to))])?;
            } else {
                let pen = pen_draw(lent.table, paper.dc(), paper.target())?;
                let lay = lay(paper, lent.bits, Drawn::Line(&pen))?;
                let from = started(sink.dc(), &pen, &lay);
                connect(lent.table, &mut lent.guest, paper, (pen, Phase::Onward), &[from, whole(lay.point(x.0, y.0))])?;
            }
        }
    }
    // 位置を終点に (装置の座標ではなく論理のまま)。
    if let Some(held) = lent.table.dc_mut(handle) {
        held.reach([x.0, y.0]);
    }
    Ok(Answer::new(TRUE))
}

/// 記録の途中のパスか DC `dc` のペンで、ゲストの点の列 (番地 `points` の `count` 個) を順に結ぶ。`onward` なら今の位置から始める。
/// 読めない点の列なら何も引かず偽。
fn join(lent: &mut Drawing<'_>, dc: Hdc, (points, count): (Va, u32), onward: bool) -> Result<bool, Halt> {
    let sink = sink(lent.table, lent.bits, dc)?;
    match &sink {
        Sink::Path(tape) => {
            let Some(read) = readable_spots(&mut lent.guest, &sink.plane()?, points, count)? else { return Ok(false) };
            if onward {
                let from = sink.position()?;
                tape.extend(lent.table, from, read.into_iter().map(Segment::Line))?;
            } else {
                tape.record(lent.table, |path| path.add(Figure::polyline(&read, false)))?;
            }
        }
        Sink::Paper(paper) if let Some(world) = worldly(lent.table, paper, lent.bits)? => {
            let Some(read) = readable_spots(&mut lent.guest, &world.plane, points, count)? else { return Ok(false) };
            let from = if onward { Some(sink.position_by(|| Ok(world.plane))?) } else { None };
            let all: Vec<Spot> = from.into_iter().chain(read).collect();
            connect(lent.table, &mut lent.guest, paper, (world.pen, if onward { Phase::Onward } else { Phase::Afresh }), &all)?;
        }
        Sink::Paper(paper) => {
            let Some(logical) = logical_points(&mut lent.guest, points, count)? else { return Ok(false) };
            let pen = pen_draw(lent.table, paper.dc(), paper.target())?;
            let lay = lay(paper, lent.bits, Drawn::Line(&pen))?;
            let from = onward.then(|| placed(sink.dc(), &lay));
            let all: Vec<Spot> = from.into_iter().chain(logical.into_iter().map(|[x, y]| whole(lay.point(x, y)))).collect();
            connect(lent.table, &mut lent.guest, paper, (pen, if onward { Phase::Onward } else { Phase::Afresh }), &all)?;
        }
    }
    Ok(true)
}

/// 点の数 `count` が `least` より少ないときの答え。足りれば `None`。負なら最後のエラーを変えずに、他は `ERROR_INVALID_PARAMETER` で FALSE。
pub(super) const fn too_few(count: DataLength, least: i32) -> Option<Answer> {
    let count = count.0.cast_signed();
    if count >= least {
        None
    } else if count < 0 {
        Some(Answer::new(FALSE))
    } else {
        Some(Answer::fail(WinError::INVALID_PARAMETER, FALSE))
    }
}

/// `Polyline`: 点の列をペンで結ぶ。各セグメントは終点を含まず、現在の位置は動かない (実機で測った規則)。
///
/// # Errors
///
/// DC でないハンドル、読めない点の列 (測っていない)、描けないペンと面。
pub fn polyline(mut lent: Drawing<'_>, (dc, points, count): (Hdc, Va, DataLength)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE));
    }
    if let Some(answer) = too_few(count, 2) {
        return Ok(answer);
    }
    if !join(&mut lent, dc, (points, count.0), false)? {
        return Err(refused(Gdi32Case::UnreadablePoint));
    }
    Ok(Answer::new(TRUE))
}

/// `PolylineTo`: 今の位置から点の列までペンで結び、位置は最後の点に移る。点の数が負なら FALSE、0 なら何もせず TRUE。
///
/// # Errors
///
/// DC でないハンドル、描けないペンと面。
pub fn polyline_to(mut lent: Drawing<'_>, (dc, points, count): (Hdc, Va, DataLength)) -> Result<Answer, Halt> {
    if dc.0 == 0 || count.0.cast_signed() < 0 {
        return Ok(Answer::new(FALSE));
    }
    let Some(last) = count.0.checked_sub(1) else { return Ok(Answer::new(TRUE)) };
    // 読めない点の列はエラーを変えずに FALSE で、位置も動かない (guest/gdibadptr.golden の plto)。
    if !join(&mut lent, dc, (points, count.0), true)? {
        return Ok(Answer::new(FALSE));
    }
    // 位置は最後の点の論理の座標。
    reach_point(lent.table, &mut lent.guest, Hgdi(dc.0), points, last)?;
    Ok(Answer::new(TRUE))
}

/// `PolyPolyline` の、折れ線ごとの点の数。2 より少ない点の折れ線があれば `None`。
#[must_use]
pub fn point_counts(words: &[[u8; 4]]) -> Option<Vec<u32>> {
    let mut lengths = Vec::new();
    let mut short = false;
    for word in words {
        let count = u32::from_le_bytes(*word);
        short |= count < 2;
        lengths.push(count);
    }
    if short { None } else { Some(lengths) }
}

/// `PolyPolyline`: 点の数の並びで区切った折れ線を、それぞれ `Polyline` と同じに引く。現在の位置は動かない。
///
/// NULL の DC は `ERROR_INVALID_HANDLE`、2 より少ない点の折れ線があれば何も描かずに `ERROR_INVALID_PARAMETER` で FALSE。点か数が
/// NULL か折れ線が無ければ最後のエラーを変えずに FALSE。全ての数を確かめてから、折れ線を順に引く。
///
/// # Errors
///
/// DC でないハンドル、読めない点と数の並び、描けないペンと面。
pub fn poly_polyline(mut lent: Drawing<'_>, (dc, points, counts, lines): (Hdc, Va, Va, Number)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE));
    }
    if points.get() == 0 || counts.get() == 0 || lines.0 == 0 {
        return Ok(Answer::new(FALSE));
    }
    let len = count_bytes(lines.0).ok_or(refused(Gdi32Case::UnreadablePoint))?;
    let bytes = lent.guest.read_vec(counts, len).map_err(|_fault| refused(Gdi32Case::UnreadablePoint))?;
    let Some(lengths) = point_counts(bytes.as_chunks::<4>().0) else {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    };
    let sink = sink(lent.table, lent.bits, dc)?;
    let mut at = points;
    for count in lengths {
        match &sink {
            Sink::Path(tape) => {
                let read = spots(&mut lent.guest, &sink.plane()?, at, count)?;
                tape.record(lent.table, |path| path.add(Figure::polyline(&read, false)))?;
            }
            Sink::Paper(paper) => {
                let logical = logical_points(&mut lent.guest, at, count)?.ok_or(refused(Gdi32Case::UnreadablePoint))?;
                let pen = pen_draw(lent.table, paper.dc(), paper.target())?;
                let lay = lay(paper, lent.bits, Drawn::Line(&pen))?;
                let all: Vec<Spot> = logical.into_iter().map(|[x, y]| whole(lay.point(x, y))).collect();
                connect(lent.table, &mut lent.guest, paper, (pen, Phase::Afresh), &all)?;
            }
        }
        at = Points(at.get()).at(count).map(Va::new).ok_or(refused(Gdi32Case::UnreadablePoint))?;
    }
    Ok(Answer::new(TRUE))
}
