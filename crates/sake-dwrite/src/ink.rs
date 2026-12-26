//! レイアウトを描く呼び出しの並び (IDWriteTextLayout::Draw が描き手へ渡す字の並び・下線・取り消し線) を作る。
//!
//! 決まりは Windows 実機 (guest/dwdraw.golden) で測った:
//! - 字の並びは、行・書式の範囲・書体・行の後ろの空白の境で分かれる。グリフごとのずらしを持つ文字列では、用字系と、字を描かない文字の境でも分かれる。
//! - 下線は、行の左から並べた字の並びのうち、効果・地域・並ぶ向きの同じ下線の続くものごとに一つで、太さと位置は幅で重みを付けた平均。
//!   取り消し線は字の並びごと。どちらも、行の後ろの空白と幅の無い並びには引かない (guest/dwunder.golden)。

use sake::end::End;
use sake::win::state;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::compose::{Composed, JUSTIFIED, Placed};
use sake_dwrite_core::trim::inked;
use super::format::Choice;
use super::fonts::Look;
use sake_dwrite_core::scripts::{Script, script_of};
use super::layout::shelf::{Place, Shelf, Word};
use super::layout::state::{Layout, Style};
use super::text::measured;
use super::typeset::{Piece, is_bare};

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

/// まとまりの幅と、右から並ぶか。
#[derive(Clone, Copy, Debug)]
struct Width {
    /// 幅。
    width: f32,
    /// 右から並ぶか。
    turned: bool,
}

/// 行の中のまとまりの置き場所。`left` は行の左の端、`backward` は右から読むか。
fn spots(widths: &[Width], left: f32, backward: bool) -> Vec<f32> {
    let mut spots = Vec::with_capacity(widths.len());
    let mut across: f32 = if backward { widths.iter().map(|one| one.width).sum() } else { 0.0 };
    let mut rest = widths;
    while let Some(head) = rest.first() {
        let length = rest.iter().position(|one| one.turned != head.turned).absent(Absent::NotFound, rest.len());
        let (run, after) = rest.split_at_checked(length).absent(Absent::PastEnd, (rest, &[]));
        rest = after;
        let forward = !backward || !head.turned;
        if backward && forward {
            across -= run.iter().map(|one| one.width).sum::<f32>();
        }
        let begun = across;
        for Width { width, .. } in run {
            spots.push(left + across);
            across = if forward { across + width } else { across - width };
        }
        if backward && forward {
            across = begun;
        }
    }
    spots
}

/// 用字系を引き継がせない文字か: 制御文字と、字を描かない文字。
const fn is_control(point: u32) -> bool {
    matches!(point, 0x00..=0x1F | 0x7F..=0x9F) || is_bare(point)
}

/// 文字の並びの、それぞれの用字系。用字系の決まらない文字は前の文字に、初めなら後の文字に従う。改行・タブなどの制御文字の続きの後は
/// 初めからやり直し、制御文字は前の文字に従う (guest/dwseams.golden)。
///
/// # 契約
/// - 後: 長さは `points` と同じ @test(neutrals_do_not_reach_across_controls)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
fn settled_scripts(points: &[u32]) -> Vec<Option<Script>> {
    let mut scripts = Vec::with_capacity(points.len());
    let mut rest = points;
    while !rest.is_empty() {
        let (mut length, mut broke) = (0_usize, false);
        for point in rest {
            if broke && !is_control(*point) {
                break;
            }
            broke |= is_control(*point);
            length = length.saturating_add(1);
        }
        let (segment, after) = rest.split_at_checked(length).absent(Absent::PastEnd, (rest, &[]));
        rest = after;
        let mut script = None;
        for point in segment {
            if script.is_none() {
                script = script_of(*point);
            }
        }
        for point in segment {
            script = script_of(*point).or(script);
            scripts.push(script);
        }
    }
    scripts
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
fn shown<'a>(own: &'a [Piece], placed: &'a Placed, turned: &[bool], mut first: usize) -> (Vec<Shown<'a>>, usize) {
    let mut listed = Vec::with_capacity(own.len().saturating_add(1));
    let sign = placed.sign.as_ref().map(|piece| Shown { piece, turned: false, first, sign: true, after: false });
    let mut signed = false;
    for (index, piece) in own.iter().enumerate() {
        if index == placed.kept.head && !signed {
            listed.extend(sign.map(|sign| Shown { first, ..sign }));
            signed = true;
        }
        if index < placed.kept.head || index >= placed.kept.tail {
            listed.push(Shown { piece, turned: turned.get(index).copied().absent_default(Absent::PastEnd), first, sign: false, after: index >= placed.kept.tail });
        }
        first = first.saturating_add(usize::from(piece.cluster.length));
    }
    if !signed {
        listed.extend(sign.map(|sign| Shown { first, ..sign }));
    }
    (listed, first)
}

/// 置いたレイアウトの、行の順の描くまとまり。`shifted` はグリフごとのずらしを持つ文字列か。
fn marks<'a>(layout: &'a Layout, composed: &'a Composed, [x, y]: [f32; 2], shifted: bool) -> Result<Vec<Mark<'a>>, End> {
    let mut marks = Vec::with_capacity(composed.pieces.len());
    let points: Vec<u32> = composed.pieces.iter().map(|piece| piece.point).collect();
    let scripts = settled_scripts(&points);
    let (mut rest, mut first, mut top, mut index) = (composed.pieces.as_slice(), 0_usize, composed.top, 0_usize);
    for (line, placed) in composed.lines.iter().enumerate() {
        let (own, after) = rest.split_at_checked(placed.line.clusters).absent(Absent::PastEnd, (rest, &[]));
        rest = after;
        let turned = composed.turned.get(index..).absent_default(Absent::PastEnd);
        let (listed, next) = shown(own, placed, turned, first);
        if placed.row.shown {
            let widths: Vec<Width> = listed.iter().map(|one| Width { width: one.piece.cluster.width, turned: one.turned }).collect();
            let end = inked(own.iter().map(|piece| &piece.cluster));
            for (one, left) in listed.iter().zip(spots(&widths, placed.across.left, !composed.turned.is_empty())) {
                let Shown { piece, turned, first: at, sign, after } = *one;
                let span = layout.styles.at(measured(at)?);
                let script = if sign { None } else { scripts.get(index.saturating_add(position(own, piece))).copied().flatten() };
                let tail = !sign && position(own, piece) >= end;
                let seam = Seam { line, span: span.first, look: piece.look, tail, turned, bare: shifted && is_bare(piece.point), script: script.filter(|_| shifted), object: piece.object, sign, after };
                marks.push(Mark { piece, style: span.value, first: at, at: [x + left, y + top + placed.row.baseline], seam });
            }
        }
        first = next;
        index = index.saturating_add(own.len());
        top += placed.row.height;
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
    let (mut numbers, mut advances, mut offsets, mut clusters) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for Mark { piece, .. } in run {
        let start = numbers.len();
        for _ in 0..piece.cluster.length {
            let glyph = if head.seam.bare { clusters.len() } else { start };
            clusters.push(u16::try_from(glyph).map_err(|_| FULL)?);
        }
        let widened = piece.cluster.width - piece.drawn.iter().map(|drawn| drawn.advance).sum::<f32>();
        for (at, drawn) in piece.drawn.iter().enumerate() {
            let (after, offset) = if at == 0 { (widened, piece.shift) } else { (0.0, piece.shift - widened) };
            numbers.push(drawn.glyph);
            advances.push(Word::Value((drawn.advance + after).to_bits()));
            offsets.extend([Word::Value(offset.to_bits()), Word::Value(0)]);
        }
    }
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
        let [at, _] = head.at;
        (width != 0.0).then_some(Lined { head, left: if head.seam.turned { at - width } else { at }, width })
    }

    /// 書体の設計の寸法 `units` を字の大きさに合わせた長さ。
    fn scaled(&self, units: i16) -> f32 {
        let [unit, ..] = self.head.piece.look.row.metrics;
        f32::from(units) * self.head.piece.size / f32::from(unit)
    }

    /// 書体の下線の、太さと、基線からの下向きのずれと、大文字の高さ。
    fn under(&self) -> [f32; 3] {
        let [_, _, _, _, tall, _, place, thick, _, _] = self.head.piece.look.row.metrics.map(u16::cast_signed);
        [self.scaled(thick), -self.scaled(place), self.scaled(tall)]
    }

    /// 取り消し線。
    fn strike(&self) -> Line {
        let [_, _, _, _, _, _, _, _, place, thick] = self.head.piece.look.row.metrics.map(u16::cast_signed);
        Line { width: self.width, thickness: self.scaled(thick), offset: -self.scaled(place), turned: self.head.seam.turned }
    }

    /// 一つにつながる下線のしるし。
    fn joint(&self) -> (u32, bool, &'a [u16]) {
        let Mark { style, seam, .. } = self.head;
        (style.effect, seam.turned, &style.locale)
    }
}

/// 行の左から並ぶ、下線の途切れない `row` の、幅で重みを付けた太さと位置の平均と、最も高い字の高さ。
fn averaged(row: &[Lined<'_>]) -> [f32; 3] {
    let (mut width, mut thickness, mut offset, mut tallest) = (0.0, 0.0, 0.0, 0.0_f32);
    for lined in row {
        let [thick, below, height] = lined.under();
        width += lined.width;
        thickness += thick * lined.width;
        offset += below * lined.width;
        tallest = tallest.max(height);
    }
    [thickness / width, offset / width, tallest]
}

/// 置いたレイアウト `composed` に現れる書体。
pub(super) fn looks(composed: &Composed) -> Vec<Look> {
    let mut looks = Vec::new();
    for piece in &composed.pieces {
        if !looks.contains(&piece.look) {
            looks.push(piece.look);
        }
    }
    looks
}

/// グリフごとのずらしを持つ文字列か: 字を描かない文字、一つの単位と一つのグリフで書けない字、字の間隔、両端揃え、右から読むレイアウトのどれかがある。
fn is_shifted(layout: &Layout, composed: &Composed) -> bool {
    let plain = |piece: &Piece| piece.cluster.length == 1 && piece.drawn.len() == 1 && !is_bare(piece.point);
    layout.format.choices.get(Choice::Text) == JUSTIFIED || !composed.turned.is_empty() || !composed.pieces.iter().all(plain) || layout.styles.all().iter().any(|span| span.value.gaps != [0.0; 3])
}

/// 行の中のオブジェクトと印の呼び出し: 初めて現れる順のオブジェクトごとに、GetMetrics と、そのオブジェクトの全ての DrawInlineObject。
fn objects(ink: &mut Ink, marks: &[Mark<'_>]) {
    let mut drawn: Vec<u32> = Vec::new();
    for mark in marks {
        let object = mark.piece.object;
        if object == 0 || drawn.contains(&object) {
            continue;
        }
        drawn.push(object);
        ink.paints.push(Paint { stroke: Stroke::Measure(object), at: mark.at, effect: mark.style.effect });
        for one in marks.iter().filter(|one| one.piece.object == object) {
            let stroke = Stroke::Inline(object, one.piece.rise.ascent);
            let [x, y] = one.at;
            ink.paints.push(Paint { stroke, at: [x + one.piece.shift, y], effect: one.style.effect });
        }
    }
}

/// `items` を、隣り合う二つが `same` で真の続きごとに分けたもの。
fn parted_runs<T>(items: &[T], same: impl Fn(&T, &T) -> bool) -> Vec<&[T]> {
    items.chunk_by(|before, after| same(before, after)).collect()
}

/// レイアウト `layout` を `origin` に描く、全ての行の字の並び、下線、取り消し線の順の呼び出し。`faces` は [`looks`] の書体の実体。
pub(super) fn strokes((layout, composed): (&Layout, &Composed), origin: [f32; 2], faces: &[(Look, u32)]) -> Result<Ink, End> {
    let shifted = is_shifted(layout, composed);
    let marks = marks(layout, composed, origin, shifted)?;
    let runs: Vec<&[Mark<'_>]> = parted_runs(&marks, |before, after| before.seam == after.seam);
    let mut ink = Ink::default();
    let text = ink.units(&layout.text)?;
    for run in &runs {
        let face = run.first().and_then(|head| faces.iter().find(|(look, _)| *look == head.seam.look)).ok_or(state("描く字の書体の実体"))?.1;
        glyphs(&mut ink, run, (text, face), (shifted, !composed.turned.is_empty()))?;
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
            let [thickness, offset, height] = averaged(joined);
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

#[cfg(test)]
mod tests {
    use super::{Width, script_of, settled_scripts, spots};

    /// 数字は、改行やタブの後では後の字の用字系になり、前の字の用字系を引き継がない (guest/dwseams.golden の a#000a1#3042)。
    #[test]
    fn neutrals_do_not_reach_across_controls() {
        let (latin, kana) = (script_of(0x61), script_of(0x3042));
        assert_eq!(settled_scripts(&[0x61, 0x31, 0x3042]), [latin, latin, kana]);
        assert_eq!(settled_scripts(&[0x61, 0x0A, 0x31, 0x3042]), [latin, latin, kana, kana]);
        assert_eq!(settled_scripts(&[0x61, 0x0D, 0x0A, 0x0A]), [latin; 4]);
        assert_eq!(settled_scripts(&[0x31, 0x09, 0x61]), [None, None, latin]);
        assert_eq!(settled_scripts(&[]), []);
    }

    /// 右から並ぶまとまりは右の端、左から並ぶ一続きは左の端から並ぶ (guest/dwdrawn.golden の aligned 4: 箱の左 4、字の幅 40、後ろの空白 8)。
    #[test]
    fn turned_clusters_start_at_their_right() {
        assert_eq!(spots(&[Width { width: 8.0, turned: false }, Width { width: 32.0, turned: false }, Width { width: 8.0, turned: true }], 4.0, true), [12.0, 20.0, 12.0]);
        assert_eq!(spots(&[Width { width: 8.0, turned: true }, Width { width: 8.0, turned: true }, Width { width: 16.0, turned: false }], 0.0, true), [32.0, 24.0, 0.0]);
        assert_eq!(spots(&[Width { width: 8.0, turned: false }, Width { width: 16.0, turned: false }, Width { width: 8.0, turned: false }], 4.0, false), [4.0, 12.0, 28.0]);
        assert_eq!(spots(&[], 4.0, true), [0.0_f32; 0]);
    }
}
