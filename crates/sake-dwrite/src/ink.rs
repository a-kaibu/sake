//! レイアウトを描く呼び出しの並び (IDWriteTextLayout::Draw が描き手へ渡す字の並び・下線・取り消し線) を作る。
//!
//! 決まりは Windows 実機 (guest/dwdraw.golden) で測った:
//! - 字の並びは、行・書式の範囲・書体・行の後ろの空白の境で分かれる。グリフごとのずらしを持つ文字列では、用字系と、字を描かない文字の境でも分かれる。
//! - 下線は、行の左から並べた字の並びのうち、効果・地域・並ぶ向きの同じ下線の続くものごとに一つで、太さと位置は幅で重みを付けた平均。
//!   取り消し線は字の並びごと。どちらも、行の後ろの空白と幅の無い並びには引かない (guest/dwunder.golden)。

use sake::end::End;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::compose::{Composed, Placed};
use sake_dwrite_core::ink::{Cell, Run as Glyphed, Start, Step, Under, Width, glyph_run, is_bare, settled_scripts, spots, starts, stepped, tops};
use sake_dwrite_core::place::parts;
use sake_dwrite_core::trim::inked;
use super::fonts::Look;
use sake_dwrite_core::scripts::Script;
use super::layout::shelf::{Place, Shelf, Word};
use super::layout::state::{Layout, Style};
use super::text::measured;
use super::typeset::Piece;

mod strokes;

pub(super) use strokes::{looks, strokes};

/// 引数の中身が 32 ビットの番地に収まらない。
const FULL: End = End::Limit(kome::Resource::BackingBytes);

/// 字の並びの、区画の中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Glyphs {
    /// DWRITE_GLYPH_RUN。
    #[save(1)]
    pub(super) run: Place,
    /// DWRITE_GLYPH_RUN_DESCRIPTION。
    #[save(2)]
    pub(super) about: Place,
}

/// 一続きの字に引く線。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub(super) struct Line {
    /// 幅。
    #[save(1)]
    pub(super) width: f32,
    /// 太さ。
    #[save(2)]
    pub(super) thickness: f32,
    /// 基線からのずれ (下向き)。
    #[save(3)]
    pub(super) offset: f32,
    /// 右から並ぶ字の線か。
    #[save(4)]
    pub(super) turned: bool,
}

/// 描くもの。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub(super) enum Stroke {
    /// DrawGlyphRun。
    #[save(1)]
    Glyphs(#[save(1)] Glyphs),
    /// DrawUnderline。線の後は、字の高さと、地域の名前の区画の中の位置。
    #[save(2)]
    Under(#[save(1)] Line, #[save(2)] f32, #[save(3)] Place),
    /// DrawStrikethrough。
    #[save(3)]
    Strike(#[save(1)] Line),
    /// 行の中のオブジェクトの GetMetrics (描き手の呼び出しではない)。
    #[save(4)]
    Measure(#[save(1)] u32),
    /// DrawInlineObject。値は行の中のオブジェクトと、その基線。
    #[save(5)]
    Inline(#[save(1)] u32, #[save(2)] f32),
}

/// 描く呼び出し一つ。
#[derive(Clone, Debug, PartialEq, Save)]
pub(super) struct Paint {
    /// 描くもの。
    #[save(1)]
    pub(super) stroke: Stroke,
    /// 左の端 (右から並ぶ字の並びは右の端) と、画素に揃える前の基線。
    #[save(2)]
    pub(super) at: [f32; 2],
    /// 描く効果のゲストのオブジェクト (無ければ 0)。
    #[save(3)]
    pub(super) effect: u32,
}

/// 字の並びの境を決めるもの。隣り合うまとまりで違えば、並びが分かれる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Seam {
    /// 行。
    line: usize,
    /// 書式の範囲の初めの位置。
    span: u32,
    /// 書体。
    look: Look,
    /// 行の後ろの空白か。
    tail: bool,
    /// 右から並ぶか。
    turned: bool,
    /// 字を描かないか (ずらしの無い文字列では偽)。
    bare: bool,
    /// 用字系 (ずらしの無い文字列では `None`)。用字系の決まらない文字は前の文字に、文字列の初めなら後の文字に従う。
    script: Option<Script>,
    /// 行の中のオブジェクトか切り詰めの印 (字は 0)。
    object: u32,
    /// 切り詰めの印か。
    sign: bool,
    /// 切り詰めた行の終わりの部分か (初めの部分と字の並びを分ける)。
    after: bool,
}

/// 描く一つのまとまり。
#[derive(Clone, Copy, Debug)]
struct Mark<'a> {
    /// まとまり。
    piece: &'a Piece,
    /// 書式。
    style: &'a Style,
    /// 初めの単位の位置。
    first: usize,
    /// 左の端 (右から並ぶなら右の端) と基線。
    at: [f32; 2],
    /// 並びの境を決めるもの。
    seam: Seam,
}

/// 行の中で描くまとまりの一つ。
#[derive(Clone, Copy, Debug)]
struct Shown<'a> {
    /// まとまり。
    piece: &'a Piece,
    /// 右から並ぶか。
    turned: bool,
    /// 文字列の初めの単位の位置。
    first: usize,
    /// 切り詰めの印か。
    sign: bool,
    /// 切り詰めた行の終わりの部分か。
    after: bool,
}

/// 行 `placed` の描くまとまり: 切り詰めた行は初めの部分、印、終わりの部分。`own` は行の全てのまとまりで、`turned` と文字の位置は全てのまとまりに渡る。
fn shown<'a>(own: &'a [Piece], placed: &'a Placed, turned: &[bool], firsts: &[usize]) -> Vec<Shown<'a>> {
    let mut listed = Vec::with_capacity(own.len().saturating_add(1));
    let end = firsts.get(own.len()).copied().absent_default(Absent::PastEnd);
    let sign = placed.sign.as_ref().map(|piece| Shown { piece, turned: false, first: end, sign: true, after: false });
    let mut signed = false;
    for (index, (piece, first)) in own.iter().zip(firsts.iter().copied()).enumerate() {
        if index == placed.kept.head && !signed {
            listed.extend(sign.map(|sign| Shown { first, ..sign }));
            signed = true;
        }
        if index < placed.kept.head || index >= placed.kept.tail {
            listed.push(Shown { piece, turned: turned.get(index).copied().absent_default(Absent::PastEnd), first, sign: false, after: index >= placed.kept.tail });
        }
    }
    if !signed {
        listed.extend(sign);
    }
    listed
}

/// 置いたレイアウトの、行の順の描くまとまり。`shifted` はグリフごとのずらしを持つ文字列か。
fn marks<'a>(layout: &'a Layout, composed: &'a Composed, [x, y]: [f32; 2], shifted: bool) -> Result<Vec<Mark<'a>>, End> {
    let mut marks = Vec::with_capacity(composed.pieces.len());
    let points: Vec<u32> = composed.pieces.iter().map(|piece| piece.point).collect();
    let scripts = settled_scripts(&points);
    let firsts = starts(composed.pieces.iter().map(|piece| piece.cluster.length));
    let ranges = parts(composed.lines.iter().map(|placed| placed.line.clusters));
    let tops = tops(composed.top, composed.lines.iter().map(|placed| placed.row.height));
    for (line, ((placed, range), top)) in composed.lines.iter().zip(ranges).zip(tops).enumerate() {
        let own = composed.pieces.get(range.clone()).absent_default(Absent::PastEnd);
        let turned = composed.turned.get(range.start..).absent_default(Absent::PastEnd);
        let held = scripts.get(range.clone()).absent_default(Absent::PastEnd);
        let listed = shown(own, placed, turned, firsts.get(range.start..).absent_default(Absent::PastEnd));
        let drawn = marks.len();
        if placed.row.shown {
            let widths: Vec<Width> = listed.iter().map(|one| Width { width: one.piece.cluster.width, turned: one.turned }).collect();
            let end = inked(own.iter().map(|piece| &piece.cluster));
            for (one, left) in listed.iter().zip(spots(&widths, placed.across.left, !composed.turned.is_empty())) {
                let Shown { piece, turned, first: at, sign, after } = *one;
                let span = layout.styles.at(measured(at)?);
                let script = if sign { None } else { held.get(position(own, piece)).copied().flatten() };
                let tail = !sign && position(own, piece) >= end;
                let seam = Seam { line, span: span.first, look: piece.look, tail, turned, bare: shifted && is_bare(piece.point), script: script.filter(|_| shifted), object: piece.object, sign, after };
                marks.push(Mark { piece, style: span.value, first: at, at: Under { left, top, baseline: placed.row.baseline }.from([x, y]), seam });
            }
        }
        // 左から並ぶ行の位置は、字の並びごとに足した幅を順に足す。
        if let Some(row) = marks.get_mut(drawn..).filter(|_| composed.turned.is_empty()) {
            let steps: Vec<Step> = core::iter::once(true).chain(row.windows(2).map(|pair| pair.first().map(|mark| mark.seam) != pair.last().map(|mark| mark.seam))).zip(row.iter()).map(|(starts, mark)| Step { width: mark.piece.cluster.width, starts }).collect();
            for (mark, left) in row.iter_mut().zip(stepped(&steps, Start { origin: x, left: placed.across.left })) {
                let [_, y] = mark.at;
                mark.at = [left, y];
            }
        }
    }
    Ok(marks)
}

/// 行のまとまり `own` の中の `piece` の番号。無ければ行の終わり。
fn position(own: &[Piece], piece: &Piece) -> usize {
    own.iter().position(|one| core::ptr::eq(one, piece)).absent(Absent::NotFound, own.len())
}

/// 描く中身: 呼び出しの並びと、引数の指す区画。
#[derive(Debug, Default)]
pub(super) struct Ink {
    /// 呼び出し。
    pub(super) paints: Vec<Paint>,
    /// 区画。
    pub(super) shelf: Shelf,
}

/// 字の並びの向きの深さ。
const fn level(backward: bool, turned: bool) -> u32 {
    match (backward, turned) {
        (false, _) => 0,
        (true, true) => 1,
        (true, false) => 2,
    }
}

impl Ink {
    /// 区画に語の並び `words` を置いた位置。
    fn words(&mut self, words: &[Word]) -> Result<Place, End> {
        self.shelf.put(words).ok_or(FULL)
    }

    /// 区画に単位の並び `units` を置いた位置。
    fn units(&mut self, units: &[u16]) -> Result<Place, End> {
        self.shelf.put_units(units).ok_or(FULL)
    }
}

/// 字の並び `run` を描く呼び出し。`text` は区画に置いた文字列、`face` は書体の実体。
#[flux_rs::spec(fn(&mut Ink, &[Mark], (Place, u32), (bool, bool)) -> Result<(), End>)]
fn glyphs(ink: &mut Ink, run: &[Mark<'_>], (text, face): (Place, u32), (shifted, backward): (bool, bool)) -> Result<(), End> {
    let Some(head) = run.first().filter(|head| head.seam.object == 0) else { return Ok(()) };
    let cells: Vec<Cell<'_>> = run.iter().map(|Mark { piece, .. }| Cell { length: piece.cluster.length, width: piece.cluster.width, shift: piece.shift, drawn: &piece.drawn }).collect();
    let Glyphed { numbers, advances, offsets, clusters } = glyph_run(&cells, head.seam.bare).ok_or(FULL)?;
    let advances: Vec<Word> = advances.into_iter().map(|advance| Word::Value(advance.to_bits())).collect();
    let offsets: Vec<Word> = offsets.into_iter().flat_map(|offset| [Word::Value(offset.to_bits()), Word::Value(0)]).collect();
    let count = measured(numbers.len())?;
    let numbers = Word::Place(ink.units(&numbers)?);
    let advances = Word::Place(ink.words(&advances)?);
    let offsets = if shifted { Word::Place(ink.words(&offsets)?) } else { Word::Value(0) };
    let length = measured(clusters.len())?;
    let clusters = Word::Place(ink.units(&clusters)?);
    let locale = Word::Place(locale(ink, head.style)?);
    let level = level(backward, head.seam.turned);
    let string = Word::Place(text.unit(head.first).ok_or(FULL)?);
    let run = ink.words(&[Word::Value(face), Word::Value(head.piece.size.to_bits()), Word::Value(count), numbers, advances, offsets, Word::Value(0), Word::Value(level)])?;
    let about = ink.words(&[locale, string, Word::Value(length), clusters, Word::Value(measured(head.first)?)])?;
    ink.paints.push(Paint { stroke: Stroke::Glyphs(Glyphs { run, about }), at: head.at, effect: head.style.effect });
    Ok(())
}

/// 書式 `style` の地域の名前を、終わりの 0 を付けて区画に置く。
#[flux_rs::spec(fn(&mut Ink, &Style) -> Result<Place, End>)]
fn locale(ink: &mut Ink, style: &Style) -> Result<Place, End> {
    let name: Vec<u16> = style.locale.iter().copied().chain([0]).collect();
    ink.units(&name)
}
