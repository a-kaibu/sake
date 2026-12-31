//! 行ごとの描く区切りと、下線と取り消し線。

use sake_winapi::step::Halt;

use super::{Ink, Line, Mark, Paint, Stroke, glyphs, locale, marks};
use crate::cases::DwriteCase;
use crate::compose::{Composed, JUSTIFIED};
use crate::fonts::Look;
use crate::format::Choice;
use crate::ink::rules::{Part, Rule, averaged, strikethrough, underline};
use crate::ink::{is_bare, leftmost, slid};
use crate::layout::state::Layout;
use crate::typeset::Piece;

/// 線の引ける字の並び。
#[derive(Clone, Copy, Debug)]
struct Lined<'a> {
    /// 初めのまとまり。
    head: &'a Mark<'a>,
    /// 左の端。
    left: f32,
    /// 幅。
    width: f32,
}

impl<'a> Lined<'a> {
    /// 並び `run` の線。行の後ろの空白か、幅が無ければ `None`。
    fn of(run: &'a [Mark<'a>]) -> Option<Self> {
        let head = run.first().filter(|head| !head.seam.tail && !head.seam.sign)?;
        let width: f32 = run.iter().map(|mark| mark.piece.cluster.width).sum();
        (width != 0.0).then_some(Lined { head, left: leftmost(head.at, width, head.seam.turned), width })
    }

    /// 下線の部分。
    fn part(&self) -> Part {
        let (rule, height) = underline(&self.head.piece.look.row.metrics, self.head.piece.size);
        Part { width: self.width, rule, height }
    }

    /// 取り消し線。
    fn strike(&self) -> Line {
        let Rule { thickness, offset } = strikethrough(&self.head.piece.look.row.metrics, self.head.piece.size);
        Line { width: self.width, thickness, offset, turned: self.head.seam.turned }
    }

    /// 一つにつながる下線のしるし。
    fn joint(&self) -> (u32, bool, &'a [u16]) {
        let Mark { style, seam, .. } = self.head;
        (style.effect, seam.turned, &style.locale)
    }
}

/// 置いたレイアウト `composed` に現れる書体。
pub(in crate::drawing) fn looks(composed: &Composed) -> Vec<Look> {
    let mut looks = Vec::new();
    for piece in &composed.pieces {
        if !looks.contains(&piece.look) {
            looks.push(piece.look);
        }
    }
    looks
}

/// グリフごとのずらしを持つ文字列か: 字を描かない文字、一つの単位と一つのグリフで書けない字、集まりに無い家族の字、字の間隔、両端揃え、
/// 右から読むレイアウトのどれかがある。
pub(super) fn is_shifted(layout: &Layout, composed: &Composed) -> bool {
    let plain = |piece: &Piece| piece.cluster.length == 1 && piece.drawn.len() == 1 && !is_bare(piece.point) && !piece.stood;
    layout.format.choices.get(Choice::Text) == JUSTIFIED || !composed.turned.is_empty() || !composed.pieces.iter().all(plain) || layout.styles.all().iter().any(|span| span.value.gaps != [0.0; 3])
}

/// 行の中のオブジェクトと印の呼び出し: 同じオブジェクトの続き (間の字は数えない) ごとに、GetMetrics と、続きの全ての DrawInlineObject。
fn objects(ink: &mut Ink, marks: &[Mark<'_>]) {
    let held: Vec<&Mark<'_>> = marks.iter().filter(|mark| mark.piece.object != 0).collect();
    for run in parted_runs(&held, |before, after| before.piece.object == after.piece.object) {
        let Some(head) = run.first() else { continue };
        let object = head.piece.object;
        ink.paints.push(Paint { stroke: Stroke::Measure(object), at: head.at, effect: head.style.effect });
        for one in run {
            let stroke = Stroke::Inline(object, one.piece.rise.ascent);
            ink.paints.push(Paint { stroke, at: slid(one.at, one.piece.shift), effect: one.style.effect });
        }
    }
}

/// `items` を、隣り合う二つが `same` で真の続きごとに分けたもの。
pub(super) fn parted_runs<T>(items: &[T], same: impl Fn(&T, &T) -> bool) -> Vec<&[T]> {
    items.chunk_by(|before, after| same(before, after)).collect()
}

/// レイアウト `layout` を `origin` に描く、全ての行の字の並び、下線、取り消し線の順の呼び出し。`faces` は [`looks`] の書体の実体。
pub(in crate::drawing) fn strokes((layout, composed): (&Layout, &Composed), origin: [f32; 2], faces: &[(Look, u32)]) -> Result<Ink, Halt> {
    let shifted = is_shifted(layout, composed);
    let marks = marks(layout, composed, origin, shifted)?;
    // 詰める組を持てるグリフのあるレイアウトは、位置ずれの配列を渡す。並びの分け方は変えない。
    let listed = shifted || composed.pieces.iter().any(|piece| piece.paired);
    let runs: Vec<&[Mark<'_>]> = parted_runs(&marks, |before, after| before.seam == after.seam);
    let mut ink = Ink::default();
    let text = ink.units(&layout.text)?;
    for run in &runs {
        let face = run.first().and_then(|head| faces.iter().find(|(look, _)| *look == head.seam.look)).ok_or_else(|| Halt::Refused(DwriteCase::Unmeasured.into()))?.1;
        glyphs(&mut ink, run, (text, face), (listed, !composed.turned.is_empty()))?;
    }
    objects(&mut ink, &marks);
    let lined: Vec<Lined<'_>> = runs.iter().filter_map(|run| Lined::of(run)).collect();
    for row in parted_runs(&lined, |before, after| before.head.seam.line == after.head.seam.line) {
        let mut row = row.to_vec();
        row.sort_by(|before, after| before.left.total_cmp(&after.left));
        for joined in parted_runs(&row, |before, after| before.head.style.underline == after.head.style.underline) {
            if joined.iter().any(|lined| !lined.head.style.underline) {
                continue;
            }
            let parts: Vec<Part> = joined.iter().map(Lined::part).collect();
            let (Rule { thickness, offset }, height) = averaged(&parts);
            for group in parted_runs(joined, |before, after| before.joint() == after.joint()) {
                let Some(Lined { head, left, .. }) = group.first() else { continue };
                let line = Line { width: group.iter().map(|lined| lined.width).sum(), thickness, offset, turned: head.seam.turned };
                let [_, y] = head.at;
                let locale = locale(&mut ink, head.style)?;
                ink.paints.push(Paint { stroke: Stroke::Under(line, height, locale), at: [*left, y], effect: head.style.effect });
            }
        }
    }
    for run in lined.iter().filter(|run| run.head.style.strike) {
        let [_, y] = run.head.at;
        ink.paints.push(Paint { stroke: Stroke::Strike(run.strike()), at: [run.left, y], effect: run.head.style.effect });
    }
    Ok(ink)
}
