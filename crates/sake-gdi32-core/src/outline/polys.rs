//! 多角形とベジエ曲線: `Polygon`・`PolyPolygon`・`PolyBezier`・`PolyBezierTo` (guest/gdipoly.golden)。

use sake_raster::gdi::figure::{Figure, Spot};
use sake_raster::gdi::scan;
use sake_winapi::args::{DataLength, Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::lines::too_few;
use super::sink::{Paper, Sink, sink};
use super::world::worldly;
use super::{FALSE, TRUE, broken, on, reach_point, readable_spots, refused, spots};
use crate::cases::Gdi32Case;
use crate::dash::Phase;
use crate::dc::Hgdi;
use crate::drawing::Drawing;
use crate::figures::{Vertices, bezier_count_fits, bezier_to_count_fits, count_address, last_used_point, split_loops};
use crate::stroke::pen_frame;

/// loop の中を選んだブラシで一度に塗り、それぞれの辺を選んだペンで引く。辺の破線は loop ごとに位相 0 から始まる。
fn draw_loops(lent: &mut Drawing<'_>, paper: &Paper, loops: &[Vec<Spot>]) -> Result<(), Halt> {
    let target = paper.target();
    let frame = pen_frame(lent.table, paper.dc(), target)?;
    let rows = scan::polygon_rows(loops, target.dc.attributes.fill_rule(), 0..i64::from(target.pixels.layout().height()));
    let rings: Vec<Figure> = loops.iter().filter_map(|verts| Figure::polyline(verts, true)).collect();
    on(lent.table, &mut lent.guest, paper, |board| board.enclose(frame.as_ref(), Phase::Afresh, &rings, &rows))
}

/// 28.4 の装置の座標の loop を、記録の途中ならパスの閉じた図形にし、他では描く。
fn put_loops(lent: &mut Drawing<'_>, sink: &Sink, loops: &[Vec<Spot>]) -> Result<(), Halt> {
    match sink {
        Sink::Path(tape) => tape.record(lent.table, |path| {
            for verts in loops {
                path.add(Figure::polyline(verts, true));
            }
        }),
        Sink::Paper(paper) => draw_loops(lent, paper, loops),
    }
}

/// `Polygon`: 多角形の中をブラシで塗り、辺をペンで引く。
///
/// 実機で測った規則 (guest/gdipoly.golden):
/// - 走査線は整数の y で、辺との交点を集めて対にし、ceil(lo)≦x<ceil(hi) を塗る。
/// - 辺は線の規則 (終点を含まない) で引く。閉じる辺も引く。
/// - 頂点が 2 つより少なければ FALSE。DC が NULL なら FALSE。
///
/// # Errors
///
/// DC でないハンドル、描けないペンとブラシと面。
pub fn polygon(mut lent: Drawing<'_>, (dc, points, count): (Hdc, Va, DataLength)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE));
    }
    if let Some(answer) = too_few(count, 2) {
        return Ok(answer);
    }
    let sink = sink(lent.table, lent.bits, dc)?;
    let world = match &sink {
        Sink::Paper(paper) => worldly(lent.table, paper, lent.bits)?,
        Sink::Path(_) => None,
    };
    let plane = match world {
        Some(world) => world.plane,
        None => sink.corner_plane()?,
    };
    // 読めない点の列はエラーを変えずに FALSE (guest/gdibadptr.golden の poly)。
    let Some(verts) = readable_spots(&mut lent.guest, &plane, points, count.0)? else { return Ok(Answer::new(FALSE)) };
    put_loops(&mut lent, &sink, &[verts])?;
    Ok(Answer::new(TRUE))
}

/// `PolyPolygon`: 複数の多角形を1度に塗り辺を引く。走査は全ての辺を集めて行う (重なりも偶奇か向きの数)。
///
/// DC が NULL、`npoly` が 1 より少なければ FALSE。
///
/// # Errors
///
/// DC でないハンドル、読めない点か数、頂点が 2 つより少ない多角形、描けないペンとブラシと面。
pub fn poly_polygon(mut lent: Drawing<'_>, (dc, points, counts, npoly): (Hdc, Va, Va, Number)) -> Result<Answer, Halt> {
    if dc.0 == 0 || npoly.0 < 1 {
        return Ok(Answer::new(FALSE));
    }
    let sink = sink(lent.table, lent.bits, dc)?;
    // 多角形ごとの頂点の数を読む。
    let mut ns = Vec::new();
    let mut total = Vertices::default();
    for i in 0..npoly.0 {
        let addr = count_address(counts, i).ok_or(broken("数の場所"))?;
        let n = u32::from_le_bytes(lent.guest.read::<4>(addr).map_err(|_fault| refused(Gdi32Case::UnreadableCount))?);
        total = total.with_polygon(n).map_err(refused)?;
        ns.push(n);
    }
    let all = spots(&mut lent.guest, &sink.plane()?, points, total.0)?;
    let loops: Vec<Vec<Spot>> = split_loops(&all, &ns);
    put_loops(&mut lent, &sink, &loops)?;
    Ok(Answer::new(TRUE))
}

/// `PolyBezier`・`PolyBezierTo` の描画。曲線を分けた折れ線を一つの描画としてなぞる。
fn draw_bezier(lent: &mut Drawing<'_>, paper: &Paper, curve: &Figure, phase: Phase) -> Result<(), Halt> {
    let Some(pen) = pen_frame(lent.table, paper.dc(), paper.target())? else { return Ok(()) };
    on(lent.table, &mut lent.guest, paper, |board| board.trace(&pen, phase, std::slice::from_ref(curve)))
}

/// `PolyBezier`: 3 次のベジェ曲線をペンで引く。記録の途中ならパスの新しい図形にする。現在の位置は使わず動かさない。
///
/// # Errors
///
/// DC でないハンドル、読めない点の列、描けないペンと面。
pub fn poly_bezier(mut lent: Drawing<'_>, (dc, points, count): (Hdc, Va, DataLength)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(FALSE));
    }
    // 実機は点の数が 3n+1 でなければ FALSE (gdipoly.golden の bez.few・bez.odd と gdipath.golden の few)。
    if !bezier_count_fits(count.0) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let sink = sink(lent.table, lent.bits, dc)?;
    let read = spots(&mut lent.guest, &sink.plane()?, points, count.0)?;
    let curve = Figure::bezier(&read).ok_or(broken("点の列"))?;
    match &sink {
        Sink::Path(tape) => tape.record(lent.table, |path| path.add(Some(curve)))?,
        Sink::Paper(paper) => draw_bezier(&mut lent, paper, &curve, Phase::Afresh)?,
    }
    Ok(Answer::new(TRUE))
}

/// `PolyBezierTo`: 現在の位置から 3 次のベジェ曲線をペンで引き (記録の途中ならパスへ足し)、位置は最後の点に移る。
///
/// # Errors
///
/// DC でないハンドル、読めない点の列、描けないペンと面。
pub fn poly_bezier_to(mut lent: Drawing<'_>, (dc, points, count): (Hdc, Va, DataLength)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(FALSE));
    }
    // 実機は点の数が 3 の倍数でなければ FALSE (gdipoly.golden の bezto.few と gdipath.golden の few)。
    if !bezier_to_count_fits(count.0) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let sink = sink(lent.table, lent.bits, dc)?;
    let read = spots(&mut lent.guest, &sink.plane()?, points, count.0)?;
    let from = sink.position()?;
    let all: Vec<Spot> = std::iter::once(from).chain(read).collect();
    let curve = Figure::bezier(&all).ok_or(broken("点の列"))?;
    match &sink {
        Sink::Path(tape) => tape.extend(lent.table, from, curve.segments)?,
        Sink::Paper(paper) => draw_bezier(&mut lent, paper, &curve, Phase::Onward)?,
    }
    // 位置は最後に使った点の論理の座標 (3 の倍数に満たない端数は使わない)。
    let last = last_used_point(count.0).ok_or(broken("点の列"))?;
    reach_point(lent.table, &mut lent.guest, Hgdi(dc.0), points, last)?;
    Ok(Answer::new(TRUE))
}
