//! 描くものの位置: 字ごとの原点と、行の中のオブジェクトの箱。描画と同じ区切りで、画素に揃える前の値を求める。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::Halt;

use super::strokes::is_shifted;
use super::{FULL, Mark, marks};
use crate::compose::Composed;
use crate::fonts::Look;
use crate::ink::{Cell, glyph_run, leftmost, slid};
use crate::layout::state::Layout;

/// 置いた字一つ。
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    /// 書体。
    pub look: Look,
    /// 字の大きさ。
    pub size: f32,
    /// グリフの番号。
    pub glyph: u16,
    /// 原点 (基線の上の点)。
    pub at: [f32; 2],
}

/// 置いた行の中のオブジェクトか切り詰めの印一つ。
#[derive(Clone, Copy, Debug)]
pub struct Stood {
    /// オブジェクト。
    pub object: u32,
    /// 切り詰めの印か。
    pub sign: bool,
    /// 左上の点。
    pub corner: [f32; 2],
    /// 幅と高さ。
    pub sides: [f32; 2],
}

/// レイアウト `layout` を原点に置いた `composed` の、字と行の中のオブジェクトの位置。
pub(crate) fn placements(layout: &Layout, composed: &Composed) -> Result<(Vec<Placement>, Vec<Stood>), Halt> {
    let shifted = is_shifted(layout, composed);
    let marks = marks(layout, composed, [0.0; 2], shifted)?;
    let mut glyphs = Vec::new();
    for run in marks.chunk_by(|before, after| before.seam == after.seam) {
        let Some(head) = run.first().filter(|head| head.seam.object == 0) else { continue };
        let cells: Vec<Cell<'_>> = run.iter().map(|Mark { piece, .. }| Cell { length: piece.cluster.length, width: piece.cluster.width, shift: piece.shift, drawn: &piece.drawn }).collect();
        let found = glyph_run(&cells, head.seam.bare).ok_or(FULL)?;
        let [mut pen, y] = head.at;
        for ((glyph, advance), offset) in found.numbers.into_iter().zip(found.advances).zip(found.offsets) {
            // 右から並ぶ字の原点は送りの分だけ左で、ずれは左向き。
            let x = if head.seam.turned { pen - advance - offset } else { pen + offset };
            pen = if head.seam.turned { pen - advance } else { pen + advance };
            glyphs.push(Placement { look: head.seam.look, size: head.piece.size, glyph, at: [x, y] });
        }
    }
    let measured = layout.measured.as_ref();
    let stood = marks
        .iter()
        .filter(|mark| mark.piece.object != 0)
        .map(|mark| {
            let (object, sign) = (mark.piece.object, mark.seam.sign);
            let metrics = if sign { measured.and_then(|measured| measured.sign) } else { measured.and_then(|measured| measured.item(object)).map(|item| item.metrics) };
            let [width, height, ..] = metrics.absent(Absent::NotFound, [0; 4]).map(f32::from_bits);
            let [x, y] = slid(mark.at, mark.piece.shift);
            let left = leftmost([x, y], mark.piece.cluster.width, mark.seam.turned);
            Stood { object, sign, corner: [left, y - mark.piece.rise.ascent], sides: [width, height] }
        })
        .collect();
    Ok((glyphs, stood))
}
