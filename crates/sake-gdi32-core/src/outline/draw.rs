//! `PolyDraw`: 点と種類の列を線とベジエ曲線で引く (guest/polydraw.golden)。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_raster::gdi::figure::{Figure, Segment, Spot, whole};
use sake_raster::gdi::path::{Bracket, Recording};
use sake_winapi::args::{DataLength, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::sink::{Sink, sink};
use super::{Drawn, FALSE, TRUE, broken, lay, logical_points, on, placed, reach_point, readable_spots, refused};
use crate::cases::Gdi32Case;
use crate::dash::Phase;
use crate::dc::Hgdi;
use crate::drawing::Drawing;
use crate::figures::device_position;
use crate::stroke::{self, Tracer, pen_draw};

/// `PT_CLOSEFIGURE`。
const CLOSE: u8 = 1;
/// `PT_LINETO`。
const LINE: u8 = 2;
/// `PT_BEZIERTO`。
const BEZIER: u8 = 4;
/// `PT_MOVETO`。
const MOVE: u8 = 6;

/// 種類の列を足した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Walked {
    /// 使えない種類か並びに当たり、その手前まで足した。
    Stopped,
    /// 全部足した。最後が閉じる印なら、閉じた輪郭の始まり。
    Ran(Option<Spot>),
}

/// 点 `spots` を種類 `types` のとおりに `from` から `record` へ足す。
///
/// 使える種類は `PT_MOVETO`、`PT_LINETO` と `PT_BEZIERTO` (どちらも `PT_CLOSEFIGURE` を付けてよい)。ベジエは 3 点ずつで、
/// 閉じる印は三つ目にだけ付く。閉じた後の線は、その輪郭の始まりから引く。
fn walk(record: &mut Recording, from: Spot, spots: &[Spot], types: &[u8]) -> Walked {
    let (mut at, mut start, mut closed) = (from, from, None);
    let mut rest = spots.iter().copied().zip(types.iter().copied());
    while let Some((spot, kind)) = rest.next() {
        let closes = match kind {
            MOVE => {
                record.lift();
                (at, start, closed) = (spot, spot, None);
                continue;
            }
            LINE => {
                record.extend(at, [Segment::Line(spot)]);
                at = spot;
                false
            }
            kind if kind == LINE | CLOSE => {
                record.extend(at, [Segment::Line(spot)]);
                true
            }
            BEZIER => {
                let (Some((second, BEZIER)), Some((third, last))) = (rest.next(), rest.next()) else { return Walked::Stopped };
                if last != BEZIER && last != BEZIER | CLOSE {
                    return Walked::Stopped;
                }
                let Some(curve) = Figure::bezier(&[at, spot, second, third]) else { return Walked::Stopped };
                record.extend(at, curve.segments);
                at = third;
                last == BEZIER | CLOSE
            }
            _ => return Walked::Stopped,
        };
        closed = closes.then_some(start);
        if closes {
            record.close();
            at = start;
        }
    }
    Walked::Ran(closed)
}

/// 面へ引く一続きの輪郭。`PT_MOVETO` から始まる並びは破線を数え直す。
struct Run {
    phase: Phase,
    bracket: Bracket,
}

/// 点と種類の列を `PT_MOVETO` の手前で分けて、それぞれの輪郭にする。使えない種類があれば `None`。
fn runs(from: Spot, spots: &[Spot], types: &[u8]) -> Result<Option<(Vec<Run>, Option<Spot>)>, Halt> {
    let mut found = Vec::new();
    let mut closed = None;
    let mut ends = Vec::new();
    for (index, kind) in types.iter().enumerate() {
        if index > 0 && *kind == MOVE {
            ends.push(index);
        }
    }
    ends.push(types.len());
    let mut taken = 0;
    for end in ends {
        let (Some(part), Some(points)) = (types.get(taken..end), spots.get(taken..end)) else { return Err(broken("点の列")) };
        taken = end;
        let mut bracket = Bracket::default();
        bracket.begin();
        let Walked::Ran(last) = walk(bracket.recording().ok_or(broken("記録の途中のパスが無い"))?, from, points, part) else { return Ok(None) };
        closed = last;
        bracket.end();
        let phase = if part.first() == Some(&MOVE) { Phase::Afresh } else { Phase::Onward };
        found.push(Run { phase, bracket });
    }
    Ok(Some((found, closed)))
}

/// `PolyDraw`: 点を種類のとおりに線とベジエ曲線で引き、位置は最後の点に移る。
///
/// 種類に使えない値か並びがあれば FALSE で位置は動かない。面へは何も描かず、記録の途中のパスにはその手前までが残る。
///
/// # Errors
///
/// 読めない点と種類の列、点が 0 個で列が NULL、描けないペンと面。
pub fn poly_draw(mut lent: Drawing<'_>, (dc, points, types, count): (Hdc, Va, Va, DataLength)) -> Result<Answer, Halt> {
    // NULL も DC でないハンドルも ERROR_INVALID_HANDLE。
    if lent.table.dc(Hgdi(dc.0)).is_none() {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE));
    }
    if count.0.cast_signed() < 0 {
        return Ok(Answer::new(FALSE));
    }
    if points.get() == 0 || types.get() == 0 {
        // 点が 0 個で列が NULL の答えは測っていない。
        return if count.0 == 0 { Err(refused(Gdi32Case::UnreadablePoint)) } else { Ok(Answer::new(FALSE)) };
    }
    let Some(last) = count.0.checked_sub(1) else { return Ok(Answer::new(TRUE)) };
    let length = usize::try_from(count.0).map_err(|_| refused(Gdi32Case::UnreadablePoint))?;
    let kinds = lent.guest.read_vec(types, length).map_err(|_fault| refused(Gdi32Case::UnreadablePoint))?;
    let sink = sink(lent.table, lent.bits, dc)?;
    let walked = match &sink {
        Sink::Path(tape) => {
            let Some(read) = readable_spots(&mut lent.guest, &sink.plane()?, points, count.0)? else { return Ok(Answer::new(FALSE)) };
            let from = sink.position()?;
            let mut walked = Walked::Stopped;
            tape.record(lent.table, |path| walked = walk(path, from, &read, &kinds))?;
            walked
        }
        Sink::Paper(paper) => {
            let Some(logical) = logical_points(&mut lent.guest, points, count.0)? else { return Ok(Answer::new(FALSE)) };
            let pen = pen_draw(lent.table, paper.dc(), paper.target())?;
            let lay = lay(paper, lent.bits, Drawn::Line(&pen))?;
            let from = placed(sink.dc(), &lay);
            let spots: Vec<Spot> = logical.into_iter().map(|[x, y]| whole(lay.point(x, y))).collect();
            match runs(from, &spots, &kinds)? {
                None => Walked::Stopped,
                Some((runs, closed)) => {
                    let nib = if pen.null() { None } else { stroke::nib(paper.target(), &pen)? };
                    let tracer = Tracer { pen, nib };
                    // 全部の輪郭が一つの描画。
                    on(lent.table, &mut lent.guest, paper, |board| {
                        for run in &runs {
                            let path = run.bracket.finished().ok_or(Halt::Broken(Broken::State("記録を終えたパスが無い")))?;
                            let Some((first, rest)) = path.figures().split_first() else { continue };
                            board.trace(&tracer, run.phase, std::slice::from_ref(first))?;
                            board.trace(&tracer, Phase::Onward, rest)?;
                        }
                        Ok(())
                    })?;
                    Walked::Ran(closed.map(|spot| device_position(spot, paper.target().by)))
                }
            }
        }
    };
    let Walked::Ran(closed) = walked else { return Ok(Answer::new(FALSE)) };
    let handle = Hgdi(dc.0);
    reach_point(lent.table, &mut lent.guest, handle, points, last)?;
    if let Some(start) = closed {
        let held = lent.table.dc_mut(handle).ok_or(broken("DC が無い"))?;
        let logical = held.place().logical();
        held.close_at(logical, start);
    }
    Ok(Answer::new(TRUE))
}
