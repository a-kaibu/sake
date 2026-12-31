//! 記録を終えたパスを描く関数: `StrokePath`・`FillPath`・`StrokeAndFillPath` (guest/pathfill.golden)。
//!
//! どれも DC のパスを取り出して使うので、使った後の DC にパスは無い。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::gdi::Rows;
use sake_raster::gdi::figure::Figure;
use sake_raster::gdi::path::{Loops, Path};
use sake_winapi::args::Hdc;
use sake_winapi::step::{Answer, Halt};

use super::using::taken;
use crate::brushing::Inside;
use crate::canvas::Target;
use crate::cases::Gdi32Case;
use crate::dash::Phase;
use crate::dc::Hgdi;
use crate::drawing::{Drawing, draw_target};
use crate::stroke::{Board, Mixing, Tracer, pen_frame};

/// TRUE。
const TRUE: u32 = 1;

/// DC `dc` のパスを取り出して、描く先の座標にしたものを `draw` で描いて TRUE。取り出せなければ [`taken`] の答え。
fn used(lent: &mut Drawing<'_>, dc: Hdc, draw: impl FnOnce(&mut Board<'_, '_>, &Path) -> Result<(), Halt>) -> Result<Answer, Halt> {
    let path = match taken(lent.table, dc)? {
        Ok(path) => path,
        Err(answer) => return Ok(answer),
    };
    let target = draw_target(lent.table, dc)?;
    // パスは DC の装置の座標で記録してあるので、描く先の座標にする。
    let path = path.displaced(target.by);
    draw(&mut Board { canvas: lent.table, guest: &mut lent.guest, dc: Hgdi(dc.0), target: &target, lit: sake_ordered::BTreeSet::default() }, &path)?;
    Ok(Answer::new(TRUE))
}

/// 塗る図形の中の、DC の塗り方の行ごとの区間。
fn loop_rows(target: &Target, loops: &Loops) -> Rows {
    loops.rows(target.dc.attributes.polyfill() == 2, 0..i64::from(target.pixels.layout().height()))
}

/// 塗る図形の中を選んだブラシで塗る。中空のブラシなら塗らない。
fn fill_loops(board: &mut Board<'_, '_>, loops: &Loops) -> Result<(), Halt> {
    let target = board.target;
    let brush = board.brush()?;
    let Some(pat) = Inside::of(board.canvas, brush, target)? else { return Ok(()) };
    board.fill_rows(&loop_rows(target, loops), &pat, Mixing::Alone)
}

/// 輪郭を選んだペン ([`pen_frame`])。伸縮で太る 1 画素のペンは拒む。
fn path_frame(board: &mut Board<'_, '_>) -> Result<Option<Tracer>, Halt> {
    let frame = pen_frame(board.canvas, board.dc, board.target)?;
    if frame.as_ref().is_some_and(|frame| frame.pen.width == 1) && board.target.dc.place().map().stretches_across() {
        return Err(Halt::Refused(Gdi32Case::MappedDrawing.into()));
    }
    Ok(frame)
}

/// `StrokePath`: パスの輪郭をペンでなぞり、パスを捨てる。開いた輪郭の終わりの画素は灯さない。
///
/// # Errors
///
/// NULL でも DC でもないハンドル、描けない面、測っていないペン。
pub fn stroke_path(mut lent: Drawing<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    used(&mut lent, dc, |board, path| {
        // 破線の位相は輪郭ごとに 0 から始まり、MoveToEx の後の数え直しの印は残る。
        match path_frame(board)? {
            Some(pen) => board.trace(&pen, Phase::Framed, path.figures()),
            None => Ok(()),
        }
    })
}

/// `FillPath`: パスの輪郭を閉じた中を、DC の塗り方でブラシで塗り、パスを捨てる。
///
/// # Errors
///
/// NULL でも DC でもないハンドル、描けない面、測っていないブラシ。
pub fn fill_path(mut lent: Drawing<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    used(&mut lent, dc, |board, path| match path.loops() {
        Some(loops) => fill_loops(board, &loops),
        None => Ok(()),
    })
}

/// `StrokeAndFillPath`: パスの輪郭を全て閉じて、中を塗ってからなぞり、パスを捨てる。
///
/// # Errors
///
/// NULL でも DC でもないハンドル、描けない面、測っていないペンとブラシ。
pub fn stroke_and_fill_path(mut lent: Drawing<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    used(&mut lent, dc, |board, path| {
        let rows = path.loops().map(|loops| loop_rows(board.target, &loops)).absent_default(Absent::Empty);
        let closed: Vec<Figure> = path.figures().iter().map(|figure| Figure { closed: true, ..figure.clone() }).collect();
        let frame = path_frame(board)?;
        board.enclose(frame.as_ref(), Phase::Framed, &closed, &rows)
    })
}
