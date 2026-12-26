//! GDI+ の文章を描く関数。
//!
//! 字の位置は二つの決め方がある。命令を実行しない白黒 (SingleBitPerPixel) と 16 の標本 (AntiAlias) は、測った幅の位置を画素か画素の 1/4 に
//! 丸めて置く。他は、同じ種類の字の並び ([`scripts`](super::scripts)) ごとに始まりを画素に丸め、命令の決めた送り幅を、測った幅に合わせて
//! 詰めるか広げて ([`spread`](super::spread)) 足していく。等幅の書体だけは、字ごとに測った位置を画素に丸める。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, GpBrush, GpFont, GpFormat, GpGraphics};
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake_raster::division::floor_div;
use sake_gdi32::text::letter::{ACROSS, FINE, POINT, Sized, Stamp, plate};
use crate::Gdiplus;
use crate::brush::Brush;
use sake_gdiplus_rules::grid::first_pixel;
use crate::objects::{self, Point};
use crate::paint::print::{Figure, Print, Rule, print};
use crate::status::{Answer, Status};
use sake_gdiplus_rules::text::SPACE;
use sake_gdiplus_rules::text::layout::Role;
use sake_gdiplus_rules::text::measure::{GRID, Size, whole};
use sake_gdiplus_rules::text::scripts::{Kind, script_of};
use sake_gdiplus_rules::text::spread::{Cell, Fit, Fitted, LEAST, Scale, Slack, fit_summed, inner, leading, settled};
use crate::text::{Hint, Laid, NO_CLIP, NO_WRAP, Order, Setting, Sign, TRAILING, Text, order_of, set_text};
use sake_vector::real::Real;
use sake_gdiplus_rules::decoration::{LaidRun, Mark, ruled, settled_at, snapped, thickness};
use sake_gdiplus_rules::ranges::Row;

/// 文章を描く関数。
pub static APIS: [Api; 1] = [api!(Gdiplus, "GdipDrawString", draw_string)];

/// 白黒の字の画素を描いて測った em の画素の数の最大。
const LARGEST: u32 = 300;
/// 灰色の字の形の描き方が Windows と合う em の画素の数の最大。これより大きい字は Windows が別の描き方にする (guest/gdiplarge.golden)。
const LARGEST_GRAY: u32 = 99;
/// ClearType の字の形の描き方が Windows と合う em の画素の数の最大 (guest/gdiplarge.golden)。
const LARGEST_COLOR: u32 = 100;
/// 画素を測ってある字の大きさの下の端。em が 1.5 画素より小さい字を、Windows は大きさによらない形と位置で描き、その決め方は測っていない。
const SMALLEST: u32 = 2;

/// 字を足すだけの測り方の、余白の em に対する割合 (1/6)。
const MARGIN: Real = Real::from_bits(0x3e2a_aaab);
/// 行の向きの、始めに寄せる位置 (StringAlignmentNear)。
const NEAR: u32 = 0;
/// 行の向きの、終わりに寄せる位置 (StringAlignmentFar)。
const FAR: u32 = 2;
/// 詰めない行の、測った幅から引く余り (1/16 画素)。
const SLACK: Real = Real::from_bits(0x3d80_0000);
/// 塗る所が送り幅からはみ出す行の、測った幅から引く余り (3/64 画素)。
const SPILL: Real = Real::from_bits(0x3d40_0000);
/// 画素の 1/6 で数える、1 画素の数。
const SIXTHS_PER_PIXEL: i64 = 6;
/// [`POINT`] の実数。
const POINTS: Real = Real::from_bits(0x4280_0000);
/// 6。余白と、詰めた空白の一番狭い幅は em の 1/6。
const SIXTH: i32 = 6;
/// 同じ数の実数。
const SIXTHS: Real = Real::from_bits(0x40c0_0000);
/// PANOSE の bProportion の、等幅 (PAN_PROP_MONOSPACED)。
const MONOSPACED: u8 = 9;
/// アクセス キーの下線を引く (HotkeyPrefixShow)。
const SHOWS_HOTKEY: u32 = 1;

/// 字の形と位置の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Style {
    /// 命令を実行しない白黒を、測った幅の位置に。
    Bare,
    /// 16 の標本を、測った幅の位置に。
    Fine,
    /// 三色を、測った幅の位置に。
    Split,
    /// 白黒を、命令の決めた送り幅で。
    Solid,
    /// 16 の標本を、命令の決めた送り幅で。
    Gray,
    /// 三色を、命令の決めた送り幅で。
    Color,
}

impl Style {
    /// 文字の滑らかさ `hint` の、描く大きさ `sized` での決め方。`declared` は描く先の倍率を掛ける前の大きさ、`fixed` は等幅の書体か。
    ///
    /// # 契約
    /// - 後: AntiAliasGridFit は、描く先の倍率を掛ける前の大きさで書体が灰色のなめらかさを断れば白黒。ClearTypeGridFit は、埋め込みのビットマップのある大きさなら白黒。SystemDefault は、字を滑らかにしない CI の Windows の設定のとおり SingleBitPerPixelGridFit と同じ。
    ///   等幅の書体の字は、埋め込みのビットマップと白黒の他は、画素より細かい測った幅の位置に置く @test(sake::guests gdipstr::the_default_host_matches_windows, sake::guests gdipsc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 滑らかさはどの値でも (場合を分けるだけ)
    fn of(hint: Hint, sized: &Sized<'_>, declared: &Sized<'_>, fixed: bool) -> Style {
        match hint {
            Hint::Solid => Style::Solid,
            Hint::Bare => Style::Bare,
            Hint::Fitted if declared.stays_solid() => Style::Solid,
            Hint::Fitted if !fixed => Style::Gray,
            Hint::Fitted | Hint::Fine => Style::Fine,
            Hint::Color if sized.has_strike() => Style::Solid,
            Hint::Color if fixed => Style::Split,
            Hint::Color => Style::Color,
        }
    }

    /// 命令の決めた送り幅で並べる字の位置の、1 画素を分ける数。
    ///
    /// # 契約
    /// - 後: 形が持つ標本の細かさ @test(sake::guests gdipstr::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Style) -> i32{v: 1 <= v && v <= 6})]
    const fn parts(self) -> i32 {
        match self {
            Style::Bare | Style::Solid => 1,
            Style::Fine | Style::Gray => FINE,
            Style::Split | Style::Color => SIXTH,
        }
    }
}

/// 置いた一字。
#[derive(Clone, Copy, Debug)]
struct Spot {
    /// 文章の中の番号。
    at: usize,
    /// グリフ。
    glyph: u16,
    /// 測った位置の x (画素)。
    x: Real,
    /// 測った幅。単位は測り方の細かさ。
    width: i64,
    /// 字の間を広げない測った幅。単位は同じ。
    untracked: i64,
}

/// 一つの行の中の、同じ種類の字の並び。
#[derive(Debug)]
struct Run {
    /// 始まりの x (画素)。
    start: Real,
    /// 線を引く、始めからの字の数と、その終わりの x (画素)。無ければ線を引かない。
    ruled: Option<(usize, Real)>,
    /// 字。印とタブは無い。
    spots: Vec<Spot>,
    /// 行の初めの並びか。
    first: bool,
    /// 行の終わりの空白の前の、終わりの並びか。後ろにタブがあれば偽。
    last: bool,
}

/// 命令の決めた送り幅で並べた字の位置。
struct Strung {
    /// 字ごとの位置 (1 画素を分けた数)。
    places: Vec<i64>,
    /// 線を引く両端 (画素)。
    ends: Option<[Real; 2]>,
}

/// 置いた一行。
struct Line {
    /// 字の範囲を測る行の上の端と、字の番号ごとの境。
    row: Option<Row>,
    /// 基線の y (画素)。
    base: Real,
    /// 字の並び (前から順)。
    runs: Vec<Run>,
}

/// 置いた文章。行は、字を足すだけの測り方なら一つ。
enum Lines {
    /// 字を足すだけの一行。
    Single(Line),
    /// 行に割り付けた行。
    Stacked(Vec<Line>),
}

impl Text<'_> {
    /// 字 `sign` のグリフ。
    ///
    /// # 契約
    /// - 拒む: 面に無い字なら `AbsentGlyph`
    /// - 後: 印の後ろの空白は空白のグリフ、印には無い @test(sake::guests gdipstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号は書体の値でどの値でも
    fn shape(&self, sign: Sign) -> Result<Option<u16>, GdiplusCase> {
        let unit = match sign {
            Sign::Mark => return Ok(None),
            Sign::Held => SPACE,
            Sign::Plain(unit) => unit,
        };
        self.found(unit).map(Some)
    }

    /// 字を足すだけの一行。
    ///
    /// # 契約
    /// - 拒む: [`Text::shape`] の拒むもの
    /// - 後: 基線は、上から、一番近い画素の数に丸めた上の高さだけ下 @test(sake::guests gdipstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも
    fn single(&self, [left, top]: [Real; 2], widths: &[i32], dots: Real) -> Result<Line, GdiplusCase> {
        let left = left + self.ruler.margin();
        let across = |units: i32| (left + self.ruler.world(units)) * dots;
        let mut sum = 0_i32;
        let mut spots = Vec::new();
        let mut ruled = (0, across(0));
        for (at, (sign, width)) in self.signs.iter().zip(widths).enumerate() {
            if let Some(glyph) = self.shape(*sign)? {
                spots.push(Spot { at, glyph, x: across(sum), width: i64::from(*width), untracked: i64::from(*width) });
            }
            sum = sum.wrapping_add(*width);
            if *sign != Sign::Plain(SPACE) || self.has(TRAILING) {
                ruled = (spots.len(), across(sum));
            }
        }
        let above = whole(self.ruler.world(i32::from(self.ruler.cells.ascent)) * dots);
        // 丸めた上の高さは、描く先の長さに戻して上の辺に足してから倍率を掛ける。ちょうど .5 の位置は、この順の丸めで下がることがある。
        Ok(Line { row: None, base: (top + Real::from_int(above) / dots) * dots, runs: vec![Run { start: across(0), ruled: Some(ruled), spots, first: true, last: true }] })
    }

    /// 字 `sign` の後ろの並びの種類。`open` は前の字の並びの種類。
    ///
    /// # 契約
    /// - 拒む: 種類を測っていない字なら `UnmeasuredLetter`
    /// - 後: 並びを区切って始まる種類。区切らなければ `None` @test(sake::guests gdippace::the_default_host_matches_windows)
    fn starts(sign: Sign, open: Kind) -> Result<Option<Kind>, GdiplusCase> {
        match sign {
            Sign::Mark | Sign::Held => Ok(None),
            Sign::Plain(unit) => script_of(unit).map(|script| script.starts(open)).ok_or(GdiplusCase::UnmeasuredLetter),
        }
    }

    /// 行に割り付けた文章 `laid` の行。
    ///
    /// # 契約
    /// - 拒む: 点を置く行なら `DottedLine`、大き過ぎる長さなら `OversizedText`、[`Text::shape`] の拒むもの
    /// - 後: 基線は、行の上から、丸めない上の高さだけ下 @test(sake::guests gdipstr::the_default_host_matches_windows)
    fn stacked(&self, top: Real, laid: &Laid, dots: Real) -> Result<Vec<Line>, GdiplusCase> {
        let fineness = self.ruler.fineness();
        let [left, ..] = self.place.rect;
        let above = self.ruler.world(i32::from(self.ruler.cells.ascent));
        let mut down = self.ruler.lowered(laid.lines.len(), self.place).ok_or(GdiplusCase::OversizedText)?;
        let mut lines = Vec::new();
        for shown in &laid.lines {
            if shown.dotted {
                return Err(GdiplusCase::DottedLine);
            }
            let shift = self.ruler.shift(shown.width, self.place).ok_or(GdiplusCase::OversizedText)?;
            let from = i64::from(shift).saturating_add(i64::from(self.ruler.margins().wrapping_div(2)));
            let across = |x: i64| i32::try_from(from.saturating_add(x)).map(|x| (left + Real::from_int(x) / fineness) * dots).map_err(|_| GdiplusCase::OversizedText);
            let mut x = 0_i64;
            let mut runs = vec![Run { start: across(0)?, ruled: None, spots: Vec::new(), first: true, last: false }];
            let mut open = Kind::Latin;
            // 行の終わりの空白でない字のある、終わりの並びの番号。
            let mut end = None;
            let shown_width = shown.width;
            let shown = shown.start..shown.end;
            let letters = laid.letters.iter().take(shown.end).skip(shown.start);
            let stop = shown.start.saturating_add(ruled(letters.map(|letter| letter.role == Role::Space)));
            // 改行の字は行の終わりの後ろ。
            let breaks = laid.letters.iter().take(shown.end).skip(shown.start).rev().take_while(|letter| matches!(letter.role, Role::Feed | Role::Hidden)).count();
            let last = shown.end.saturating_sub(breaks);
            let mut edges = Vec::new();
            for (at, (letter, sign)) in laid.letters.iter().zip(self.signs).enumerate().take(shown.end).skip(shown.start) {
                let after = laid.tabs.step(x, letter);
                if at < last {
                    edges.push(across(x)?);
                }
                match letter.role {
                    Role::Ink(_) | Role::Space | Role::Held => {
                        if let Some(kind) = Self::starts(*sign, open)? {
                            open = kind;
                            let first = runs.iter().all(|run| run.spots.is_empty());
                            runs.push(Run { start: across(x)?, ruled: None, spots: Vec::new(), first, last: false });
                        }
                        if letter.role != Role::Space {
                            end = runs.len().checked_sub(1);
                        }
                        if let (Some(glyph), Some(run)) = (self.shape(*sign)?, runs.last_mut()) {
                            run.spots.push(Spot { at, glyph, x: across(x)?, width: letter.advance, untracked: letter.untracked });
                            if at < stop {
                                run.ruled = Some((run.spots.len(), across(after)?));
                            }
                        }
                    }
                    Role::Tab => {
                        open = Kind::Latin;
                        end = None;
                        runs.push(Run { start: across(x)?, ruled: Some((0, across(after)?)), spots: Vec::new(), first: false, last: false });
                        runs.push(Run { start: across(after)?, ruled: None, spots: Vec::new(), first: false, last: false });
                    }
                    Role::Feed | Role::Hidden | Role::Mark => {}
                }
                x = after;
            }
            if let Some(run) = end.and_then(|end| runs.get_mut(end)) {
                run.last = true;
            }
            let base = (top + Real::from_int(down) / fineness + above) * dots;
            // 行の終わりの番号の境は、行の幅の右の端。折り返しや改行の前の行末の空白は幅に無い。
            // 折り返さずに文章の途中で切れた行は、切れ目の空白も境の内。
            let cut = self.has(NO_WRAP) && breaks == 0 && shown.end < laid.letters.len();
            edges.push(across(if cut { x } else { shown_width })?);
            let upper = top + Real::from_int(down) / fineness;
            let row = Row { start: shown.start, edges, top: upper * dots, bottom: (upper + Real::from_int(self.ruler.line()) / fineness) * dots };
            lines.push(Line { row: Some(row), base, runs });
            down = down.checked_add(self.ruler.line()).ok_or(GdiplusCase::OversizedText)?;
        }
        Ok(lines)
    }

    /// 基線 `base` の並びの、`from` から `to` までに引く線。`dots` は描く先の長さ 1 の画素の数。
    ///
    fn rules(&self, base: Real, ends: [Real; 2], dots: Real) -> Vec<Rule> {
        let mut rules = Vec::new();
        for Mark { down, width } in self.marks.into_iter().flatten() {
            let y = base + self.ruler.world(down) * dots;
            rules.push(Rule { ends: ends.map(|x| Point { x, y }), width: thickness(self.ruler.world(width) * dots) });
        }
        rules
    }

    /// 描く字の画素。`dots` は描く先の長さ 1 の画素の数。
    ///
    /// # 契約
    /// - 拒む: 測っていない大きさなら `UnmeasuredLetterSize`、読めないか測っていない形の字なら `UndrawableLetter`、
    ///   [`Text::single`] と [`Text::stacked`] と [`Text::placed`] と [`Text::spread`] の拒むもの
    /// - 後: 上の規則の画素 @test(sake::guests gdipstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    fn drawn(&self, size: Size, setting: Setting, dots: Real) -> Result<Figure, GdiplusCase> {
        let (lines, mut molds, em, down) = self.molded(size, setting, dots)?;
        let (style, sized) = (molds.style, molds.sized);
        let quarter = |value: Real| i64::from(whole(value * Real::from_int(FINE)));
        let sixth = |value: Real| i64::from(whole(value * SIXTHS));
        let (mut rows, mut rules) = (Vec::new(), Vec::new());
        for line in lines.each() {
            let base = match (&lines, style) {
                (Lines::Single(_), Style::Gray) => floor_div(down, i64::from(FINE)),
                (Lines::Single(_) | Lines::Stacked(_), _) => pixel(line.base),
            };
            for run in &line.runs {
                let mut inked = Vec::new();
                let mut span = run.ruled.map(|(_, stop)| (line.base, [run.start, stop]));
                match style {
                    Style::Fine => {
                        for spot in &run.spots {
                            inked.extend(sized.fine(spot.glyph, (quarter(spot.x), quarter(line.base))).ok_or(GdiplusCase::UndrawableLetter)?);
                        }
                    }
                    Style::Bare => {
                        for spot in &run.spots {
                            let shape = sized.bare(spot.glyph).ok_or(GdiplusCase::UndrawableLetter)?;
                            inked.extend(shape.iter().map(|row| row.moved(pixel(spot.x), base)));
                        }
                    }
                    Style::Split => {
                        for spot in &run.spots {
                            let at = sixth(spot.x);
                            let shape = sized.colored(spot.glyph, at.rem_euclid(ACROSS)).ok_or(GdiplusCase::UndrawableLetter)?;
                            inked.extend(shape.rows.iter().map(|row| row.moved(floor_div(at, ACROSS), base)));
                        }
                    }
                    Style::Solid | Style::Gray | Style::Color => {
                        let parts = i64::from(style.parts());
                        let places = if self.is_fixed() {
                            run.spots.iter().map(|spot| pixel(spot.x)).collect()
                        } else {
                            let (Strung { places, ends }, base) = self.arrange(&lines, line, run, &mut molds, (em, dots))?;
                            span = ends.map(|ends| (base, ends)).or(span.filter(|_| run.spots.is_empty()));
                            places
                        };
                        for (spot, place) in run.spots.iter().zip(places) {
                            let rows = &molds.stamp((spot.glyph, place.rem_euclid(parts)))?.rows;
                            inked.extend(rows.iter().map(|row| row.moved(floor_div(place, parts), base)));
                        }
                    }
                }
                rows.extend(plate(&inked).ok_or(GdiplusCase::OversizedText)?);
                if let Some((base, ends)) = span {
                    rules.extend(self.rules(base, ends, dots));
                }
            }
        }
        Ok(Figure { rows, rules, smooth: self.hint == Hint::Fine })
    }

    /// 字の範囲を測る行。字の左の境は、描くときの位置。
    ///
    /// # 契約
    /// - 拒む: [`Text::molded`] と [`Text::arrange`] の拒むもの
    /// - 後: 行に割り付けた行だけ。詰める書体の白黒と灰色と三色の字は画素に置いた位置、他は測った幅の位置 @test(sake::guests gdiprange::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    pub(super) fn rows(&self, size: Size, setting: Setting, dots: Real) -> Result<Vec<Row>, GdiplusCase> {
        let (lines, mut molds, em, _) = self.molded(size, setting, dots)?;
        let paced = matches!(molds.style, Style::Solid | Style::Gray | Style::Color) && !self.is_fixed();
        let mut rows = Vec::new();
        for line in lines.each() {
            let Some(mut row) = line.row.clone() else { continue };
            if paced {
                for run in &line.runs {
                    let (Strung { places, .. }, _) = self.arrange(&lines, line, run, &mut molds, (em, dots))?;
                    for (spot, place) in run.spots.iter().zip(places) {
                        let x = |place: i64| i32::try_from(place).map(|place| Real::from_int(place) / Real::from_int(molds.style.parts())).map_err(|_| GdiplusCase::OversizedText);
                        if let Some(edge) = row.edges.get_mut(spot.at.saturating_sub(row.start)) {
                            *edge = x(place)?;
                        }
                    }
                }
            }
            rows.push(row);
        }
        Ok(rows)
    }

    /// 並び `run` の、画素に置いた字の位置と、線を引く基線。
    ///
    /// # 契約
    /// - 拒む: [`Text::placed`] と [`Text::spread`] の拒むもの
    /// - 後: 字を足すだけの行は [`Text::placed`]、他は [`Text::spread`] @test(sake::guests gdippace::the_default_host_matches_windows)
    /// - 変える: molds
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[flux_rs::spec(fn(&Self, &Lines, &Line, &Run, &mut Molds, (Real, Real)) -> Result<(Strung, Real), GdiplusCase>)]
    fn arrange(&self, lines: &Lines, line: &Line, run: &Run, molds: &mut Molds<'_>, (em, dots): (Real, Real)) -> Result<(Strung, Real), GdiplusCase> {
        Ok(match lines {
            Lines::Single(_) => (self.placed(run, molds, (em, dots))?, line.base),
            Lines::Stacked(_) => (self.spread(run, molds, em)?, snapped(line.base, em)),
        })
    }

    /// 字の形を作るものと、置いた行。`dots` は描く先の長さ 1 の画素の数。
    ///
    /// # 契約
    /// - 拒む: 測っていない大きさなら `UnmeasuredLetterSize`、[`Text::single`] と [`Text::stacked`] の拒むもの
    /// - 後: 行と、形を覚える [`Molds`] と、em の画素の数と、灰色の一行の基線 (1/4 画素) @test(sake::guests gdipstr::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも
    fn molded(&self, size: Size, setting: Setting, dots: Real) -> Result<(Lines, Molds<'_>, Real, i64), GdiplusCase> {
        let em = self.ruler.size * dots;
        let sized = |em: Real| {
            let ppem = u32::try_from(whole(em)).ok().filter(|ppem| (SMALLEST..=LARGEST).contains(ppem)).ok_or(GdiplusCase::UnmeasuredLetterSize)?;
            Ok(Sized { file: self.font.0, face: self.font.1, ppem, bold: self.bold, slanted: self.slanted })
        };
        // 形の大きさは、倍率を大きさの逆数で求めて大きさに掛け直すので、ちょうど .5 の幾つかで一つ小さい。
        let unscaled = self.ruler.size;
        let (paced, sized) = (sized(em)?, sized(unscaled * (em * (Real::ONE / unscaled)))?);
        // gasp は、描く先の倍率を掛ける前の大きさで決まる。表を引くだけなので、描ける大きさに限らない。
        let declared = Sized { file: self.font.0, face: self.font.1, ppem: u32::try_from(whole(self.ruler.size)).map_err(|_| GdiplusCase::UnmeasuredLetterSize)?, bold: false, slanted: false };
        let style = Style::of(self.hint, &paced, &declared, self.is_fixed());
        let most = match style {
            Style::Solid | Style::Bare => LARGEST,
            Style::Gray | Style::Fine => LARGEST_GRAY,
            Style::Split | Style::Color => LARGEST_COLOR,
        };
        if paced.ppem > most {
            return Err(GdiplusCase::UnmeasuredLetterSize);
        }
        // 作る太字と斜体は、Windows の実測と画素が合う描き方だけを描く (docs/measured/gdiplus.md)。
        let matched = match style {
            Style::Solid | Style::Bare => true,
            Style::Fine => !self.bold && matches!(self.hint, Hint::Fitted),
            Style::Gray | Style::Split | Style::Color => false,
        };
        if (self.bold || self.slanted) && !matched {
            return Err(GdiplusCase::DecoratedText);
        }
        let lines = match setting {
            Setting::Summed(widths) => {
                Lines::Single(self.single(size.corner, &widths, dots)?)
            }
            Setting::Laid(laid) => {
                let [_, top, ..] = self.place.rect;
                Lines::Stacked(self.stacked(top, &laid, dots)?)
            }
        };
        let quarter = |value: Real| i64::from(whole(value * Real::from_int(FINE)));
        // 字を足すだけの行の灰色の字は、縦だけ画素より細かく置く。
        let (paced, down) = match (&lines, style) {
            (Lines::Single(line), Style::Gray) => (sized, quarter(line.base)),
            (Lines::Single(_), _) => (sized, 0),
            (Lines::Stacked(_), _) => (paced, 0),
        };
        let molds = Molds { sized, down: down.rem_euclid(i64::from(FINE)), paced, style, held: BTreeMap::new() };
        Ok((lines, molds, em, down))
    }


    /// 等幅の書体として、字の間を詰めも広げもしないか。
    ///
    /// # 契約
    /// - 後: post の isFixedPitch か、PANOSE の bProportion が等幅なら真 @test(sake::guests gdipstr::the_default_host_matches_windows)
    const fn is_fixed(&self) -> bool {
        let (_, face) = self.font;
        face.fixed_pitch || face.panose.proportion == MONOSPACED
    }

    /// 並び `run` の字の、詰め方と広げ方を決める値。
    ///
    /// # 契約
    /// - 拒む: 面に空白が無ければ `AbsentGlyph`、[`Molds::stamp`] の拒むもの
    /// - 後: 空白のグリフは、印の後ろの空白と改行しない空白も @test(sake::guests gdippace::the_default_host_matches_windows)
    /// - 変える: molds
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    fn cells(&self, run: &Run, molds: &mut Molds<'_>) -> Result<Vec<Cell>, GdiplusCase> {
        let space = self.found(SPACE)?;
        let mut cells = Vec::with_capacity(run.spots.len());
        for spot in &run.spots {
            cells.push(Cell { nominal: spot.width, untracked: spot.untracked, step: molds.stamp((spot.glyph, 0))?.step, blank: spot.glyph == space });
        }
        Ok(cells)
    }

    /// 並び `run` の右の余り。画素の 1/[`POINT`] で数える。
    ///
    /// # 契約
    /// - 拒む: [`Molds::stamp`] の拒むもの
    /// - 後: 前後の空白を除いた字を命令の決めた幅で並べたときの、送り幅の和から、最も右まで塗る字の右の端を引いた長さ。空白だけなら 0 @test(sake::guests gdippace::the_default_host_matches_windows)
    /// - 変える: molds
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    #[flux_rs::spec(fn(&Run, &[Cell], &mut Molds) -> Result<i64, GdiplusCase>)]
    fn tail(run: &Run, cells: &[Cell], molds: &mut Molds<'_>) -> Result<i64, GdiplusCase> {
        let mut end = 0_i64;
        let mut reach: Option<i64> = None;
        for spot in run.spots.get(inner(cells)).absent_default(Absent::PastEnd) {
            let stamp = molds.stamp((spot.glyph, 0))?;
            let ink = end.saturating_add(stamp.edge);
            reach = Some(reach.map(|reach| reach.max(ink)).absent(Absent::Unset, ink));
            end = end.saturating_add(i64::from(stamp.step).saturating_mul(POINT));
        }
        Ok(reach.map(|reach| end.saturating_sub(reach)).absent(Absent::Empty, 0))
    }

    /// 字を足すだけの行の字 `spots` (両端の空白を除く) の、左右の端の字の墨が送り幅の内に残す画素の 1/16 の数 [左, 右]。はみ出せば負。
    ///
    /// DirectWrite の GDI と同じ幅の字の寸法 (`GetGdiCompatibleGlyphMetrics`) と同じ値を使う。塗る所の端は画素の 1/6 に丸める。
    ///
    /// # 契約
    /// - 拒む: [`Molds::stamp`] の拒むもの
    /// - 後: 端の字から送り幅を足しながら取った余白の一番小さい値。余白と送り幅は設計の単位に丸めてから `scale` で画素にする
    ///   @test(sake::guests gdiptail::the_default_host_matches_windows) @test(sake::guests gdippace::the_default_host_matches_windows)
    /// - 変える: molds
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    ///
    /// 篩型で絞らない: 番号はどの値でも
    fn overhangs(spots: &[Spot], molds: &mut Molds<'_>, upm: i64, scale: i64) -> Result<[i64; 2], GdiplusCase> {
        let ppem = i64::from(molds.paced.ppem);
        let mut reach = |left: bool| {
            let (mut along, mut least) = (0_i64, None::<i64>);
            for at in 0..spots.len() {
                let at = if left { at } else { spots.len().saturating_sub(at.saturating_add(1)) };
                let Some(spot) = spots.get(at) else { break };
                let stamp = molds.stamp((spot.glyph, 0))?;
                let step = i64::from(stamp.step);
                let sixth = |at: i64| floor_div(at.saturating_mul(SIXTHS_PER_PIXEL).saturating_add(POINT / 2), POINT);
                let bearing = if left { sixth(stamp.near) } else { step.saturating_mul(SIXTHS_PER_PIXEL).saturating_sub(sixth(stamp.edge)) };
                let designed = |length: i64, per: i64| {
                    let whole = ppem.saturating_mul(per);
                    let rounded = floor_div(length.saturating_abs().saturating_mul(upm).saturating_mul(2).saturating_add(whole), whole.saturating_mul(2));
                    rounded.saturating_mul(length.signum())
                };
                let sixteenths = |units: i64| units.saturating_mul(scale) / 0x1000;
                let at = along.saturating_add(sixteenths(designed(bearing, SIXTHS_PER_PIXEL)));
                least = Some(least.map(|least| least.min(at)).absent(Absent::Unset, at));
                along = along.saturating_add(sixteenths(designed(step, 1)));
            }
            Ok::<_, GdiplusCase>(least.absent(Absent::Empty, 0))
        };
        Ok([reach(true)?, reach(false)?])
    }

    /// 字を足すだけの行の字 `spots` (両端の空白を除く) の、詰め方を決める値。`em` は em の画素の数。
    ///
    /// # 契約
    /// - 拒む: 端の字の墨が余白より外へはみ出せば `OverhangingLetter`、[`Text::overhangs`] の拒むもの
    /// - 後: 寄せる側の余白の画素の数に、はみ出しを足した数まで詰めずに吸う。中央はその小さい方の 2 倍
    ///   @test(sake::guests gdiptail::the_default_host_matches_windows) @test(sake::guests gdippace::the_default_host_matches_windows)
    /// - 変える: molds
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    fn fit(&self, spots: &[Spot], molds: &mut Molds<'_>, em: Real) -> Result<(Fit, bool), GdiplusCase> {
        let margin = if self.ruler.typographic { Real::ZERO } else { em * MARGIN };
        let units = Real::from_int(i32::from(self.ruler.cells.em));
        let (upm, scale) = (i64::from(self.ruler.cells.em), i64::from(whole(em / units * Real::from_int(0x1_0000))));
        let [left, right] = Self::overhangs(spots, molds, upm, scale)?;
        let widest = margin * Real::from_int(16);
        let beyond = |reach: i64| i32::try_from(reach).map(|reach| widest.below(Real::from_int(reach).minus())).map_err(|_| GdiplusCase::OversizedText);
        let beyond = beyond(left)? || beyond(right)?;
        let room = |reach: i64| i64::from(margin.floored()).saturating_add(reach / 16);
        let limit = match self.place.align {
            NEAR => room(right),
            FAR => room(left),
            _ => room(left).min(room(right)).saturating_mul(2),
        };
        Ok((Fit { scale, upm, limit, room: None }, beyond))
    }

    /// 字を足すだけの行の並び `run` の、字ごとの画素の列。`em` は em の、`dots` は長さ 1 の画素の数。
    ///
    /// # 契約
    /// - 拒む: 大き過ぎる長さなら `OversizedText`、[`Text::cells`] と [`Text::fit`] の拒むもの
    /// - 後: 寄せる向きに吸った画素の数をずらして画素に丸めた始まりに、[`fit_summed`] の幅を足した列
    ///   @test(sake::guests gdippace::the_default_host_matches_windows) @test(sake::guests gdipstr::the_default_host_matches_windows)
    /// - 変える: molds
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[flux_rs::spec(fn(&Self, &Run, &mut Molds, (Real, Real)) -> Result<Strung, GdiplusCase>)]
    fn placed(&self, run: &Run, molds: &mut Molds<'_>, (em, dots): (Real, Real)) -> Result<Strung, GdiplusCase> {
        let cells = self.cells(run, molds)?;
        let inside = inner(&cells);
        let long = |units: i64| i32::try_from(units).map(|units| self.ruler.world(units) * dots).map_err(|_| GdiplusCase::OversizedText);
        let (mut fit, beyond) = self.fit(run.spots.get(inner(&cells)).absent_default(Absent::PastEnd), molds, em)?;
        if beyond {
            let width = cells.iter().take(inside.end).skip(inside.start).fold(0_i64, |sum, cell| sum.saturating_add(cell.nominal));
            let margin = if self.ruler.typographic { 0 } else { i64::from((em * MARGIN).floored()) };
            let past = Self::tail(run, &cells, molds)?;
            fit.room = Some(molds.room(long(width)?, past, em).ok_or(GdiplusCase::OversizedText)?.saturating_add(margin));
        }
        let Fitted { widths, absorbed } = fit_summed(&cells, fit);
        let absorbed = Real::from_int(i32::try_from(absorbed).map_err(|_| GdiplusCase::OversizedText)?);
        let slid = match self.place.align {
            NEAR => Real::ZERO,
            FAR => absorbed,
            _ => absorbed / Real::from_int(2),
        };
        let origin = run.start + slid;
        let parts = i64::from(molds.style.parts());
        let start = pixel(origin).saturating_mul(parts);
        let mut places = Vec::with_capacity(cells.len());
        // 始めの空白の後ろは、測った幅の和を、形の細かさに丸めた所。
        let fine = |width: Real| i64::from(settled_at(width, molds.style.parts()));
        let mut leading = 0_i64;
        for cell in cells.iter().take(inside.start) {
            places.push(start.saturating_add(fine(long(leading)?)));
            leading = leading.saturating_add(cell.nominal);
        }
        let mut at = start.saturating_add(fine(long(leading)?));
        let mut used = 0_i64;
        for (index, step) in widths.into_iter().enumerate().skip(inside.start) {
            places.push(at);
            at = at.saturating_add(step.saturating_mul(parts));
            if index < inside.end {
                used = used.saturating_add(step);
            }
        }
        let from = Real::from_int(whole(origin)) + long(leading)?;
        let to = from + Real::from_int(i32::try_from(used).map_err(|_| GdiplusCase::OversizedText)?);
        Ok(Strung { places, ends: (used > 0).then_some([from, to]) })
    }

    /// 行に割り付けた並び `run` の、字ごとの画素の列。`em` は em の画素の数。
    ///
    /// # 契約
    /// - 拒む: 大き過ぎる長さなら `OversizedText`、[`Text::cells`] と [`Text::tail`] の拒むもの
    /// - 後: [`settled`] の分だけずらして画素に丸めた始まりに、[`Scale::fit_laid`] の幅を足して丸めた画素を足した列 @test(sake::guests gdippace::the_default_host_matches_windows)
    /// - 変える: molds
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[flux_rs::spec(fn(&Self, &Run, &mut Molds, Real) -> Result<Strung, GdiplusCase>)]
    fn spread(&self, run: &Run, molds: &mut Molds<'_>, em: Real) -> Result<Strung, GdiplusCase> {
        let cells = self.cells(run, molds)?;
        let scale = Scale { em };
        let letters = inner(&cells).len();
        let tail = sampled(Self::tail(run, &cells, molds)?).ok_or(GdiplusCase::OversizedText)?;
        let slack = Slack { tail: scale.units(tail), margin: if self.ruler.typographic { 0 } else { LEAST }, lead: leading(&cells) };
        let (change, shift) = settled(scale.missing(&cells), slack, (self.place.align, run.first && letters > 1, run.last));
        let shift = i32::try_from(shift).map_err(|_| GdiplusCase::OversizedText)?;
        let slid = Real::from_int(shift) * em / GRID;
        let from = run.start + slid;
        let start = pixel(from);
        let (mut along, mut ruled_width) = (0_i64, 0_i64);
        let count = run.ruled.map(|(count, _)| count).absent(Absent::Unset, 0);
        let mut places = Vec::with_capacity(cells.len());
        let parts = molds.style.parts();
        let start = start.saturating_mul(i64::from(parts));
        for (index, width) in scale.fit_laid(&cells, change).into_iter().enumerate() {
            places.push(start.saturating_add(scale.parts(along, parts).ok_or(GdiplusCase::OversizedText)?));
            along = along.saturating_add(width);
            if index < count {
                ruled_width = along;
            }
        }
        let long = |units: i64| i32::try_from(units).map(|units| Real::from_int(units) * em / GRID).map_err(|_| GdiplusCase::OversizedText);
        let ends = match run.ruled {
            Some((_, stop)) => {
                let fitted = if ruled_width > 0 { Some(long(ruled_width)?) } else { None };
                LaidRun { last: run.last, letters, from, measured: stop + slid, fitted }.ends()
            }
            None => None,
        };
        Ok(Strung { places, ends })
    }
}

impl Lines {
    /// 全ての行。
    const fn each(&self) -> &[Line] {
        match self {
            Lines::Single(line) => std::slice::from_ref(line),
            Lines::Stacked(lines) => lines.as_slice(),
        }
    }
}

/// 一つの文章で使う、画素の境に置く字の形。
struct Molds<'a> {
    /// 書体の大きさ。
    sized: Sized<'a>,
    /// 16 の標本の形を下へずらす、画素の 1/[`FINE`] の数。
    down: i64,
    /// 送り幅の大きさ。
    paced: Sized<'a>,
    /// 形の決め方。
    style: Style,
    /// グリフごとの、作った形。
    held: BTreeMap<(u16, i64), Stamp>,
}

impl Molds<'_> {
    /// 測った幅が `width` 画素の並びに、命令の決めた送り幅で入れてよい画素の数。`past` は画素の 1/[`POINT`] で数えた右の余り、`em` は em の画素の数。
    ///
    /// # 契約
    /// - 拒む: 大き過ぎる余りなら `None`
    /// - 後: 余りがあれば、測った幅から [`SLACK`] を引いて丸めた数に、[`SIXTH`] に丸めた余りの画素の数と 1 を足す。
    ///   塗る所が送り幅からはみ出せば、はみ出す長さと [`SPILL`] を引いてから丸める @test(sake::guests gdiptail::the_default_host_matches_windows) @test(sake::guests gdippace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    fn room(&self, width: Real, past: i64, em: Real) -> Option<i64> {
        let near = sampled(past)?;
        if near.below(Real::ZERO) {
            return Some(pixel(width + Real::from_int(i32::try_from(past).ok()?) / POINTS - SPILL));
        }
        let ppem = Real::from_int(i32::try_from(self.sized.ppem).ok()?);
        let units = Real::from_int(whole(near * GRID / ppem));
        Some(pixel(width - SLACK).saturating_add(i64::from((units * em / GRID).floored())).saturating_add(1))
    }

    /// グリフ `glyph` の形。
    ///
    /// # 契約
    /// - 拒む: 読めないか測っていない形の字なら `UndrawableLetter`
    /// - 後: [`Style`] の決める形 @test(sake::guests gdipstr::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 形を覚えるだけで、答えは変わらない
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&mut Self, (u16, i64)) -> Result<&Stamp, GdiplusCase>)]
    fn stamp(&mut self, (glyph, right): (u16, i64)) -> Result<&Stamp, GdiplusCase> {
        let stamp = self.held.entry((glyph, right)).or_try_insert_with(|| {
            let (style, down) = (self.style, self.down);
            let made = |sized: &Sized<'_>| {
                let stamp = match style {
                    Style::Gray => sized.gray(glyph, (right, down)),
                    Style::Split | Style::Color => sized.colored(glyph, right),
                    Style::Bare | Style::Fine | Style::Solid => sized.solid(glyph),
                };
                stamp.ok_or(GdiplusCase::UndrawableLetter)
            };
            let mut stamp = made(&self.sized)?;
            if self.paced.ppem != self.sized.ppem {
                stamp.step = made(&self.paced)?.step;
            }
            Ok(stamp)
        })?;
        Ok(stamp)
    }
}

/// 画素の 1/[`POINT`] で数えた右の余り `past` の、塗る所の右の端を横の標本の数で数え直した画素の数。
///
/// # 契約
/// - 拒む: 大き過ぎる余りなら `None`
/// - 後: 画素の 1/[`SIXTH`] の一番近い数、同じ近さなら小さい方 @test(sake::guests gdiptail::the_default_host_matches_windows) @test(sake::guests gdippace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも
fn sampled(past: i64) -> Option<Real> {
    let spill = Real::from_int(i32::try_from(past).ok()?.checked_neg()?);
    Some((Real::from_int(whole(spill * SIXTHS / POINTS)) / SIXTHS).minus())
}

/// 位置 `value` の画素。
///
/// # 契約
/// - 後: 一番近い画素の境 @test(sake::guests gdipstr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
fn pixel(value: Real) -> i64 {
    i64::from(whole(value))
}

/// `GdipDrawString(描く先, 文章, 長さ, フォント, 長方形, 並べ方, 筆)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`set_text`] と [`Text::drawn`] と [`print`] の拒むもの、太らせる字か傾ける字で描き方が実測と合わないものなら `DecoratedText`、
///   アクセス キーの下線を引く並べ方なら `UnderlinedHotkey`、一色でない筆なら `PatternedText`
/// - 後: 起きていなければ GdiplusNotInitialized、描く先・文章・フォント・長方形・筆のどれかが NULL なら InvalidParameter、長さが -1 より小さければ OutOfMemory で、
///   どれも何も描かない。並べ方が NULL なら既定の並べ方。他は文章を描いた [`print`] の答え @test(sake::guests gdipstr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpGraphics, Va, DataLength, GpFont, Va, GpFormat, GpBrush)) -> Result<Reply, End>)]
fn draw_string(ctx: &mut Ctx<'_, '_, Gdiplus>, (graphics, text, length, font, rect, format, brush): (GpGraphics, Va, DataLength, GpFont, Va, GpFormat, GpBrush)) -> Result<Reply, End> {
    const API: &str = "GdipDrawString";
    if let Some(status) = objects::refused_pointers(ctx, &[text, rect]) {
        return Ok(status.reply());
    }
    let Ok(brush) = objects::held_object::<Brush>(ctx, API, brush.0)? else { return Ok(Status::InvalidParameter.reply()) };
    let (graphics, mut order) = match order_of(ctx, API, (graphics.0, text, length.0.cast_signed(), font.0, rect, format.0))? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    // 画素で整数になる移動は長方形の左上に足すのと同じ (guest/gdipshift.golden)。端数のある移動は丸めが違う。
    if let Some((zoom, shift)) = graphics.placing().uniform() {
        if ![shift.x, shift.y].iter().all(|moved| { let pixels = *moved * graphics.page.dots(); Real::from_int(pixels.floored()).equals(pixels) }) {
            return Err(unsupported(API, GdiplusCase::TransformedDrawing));
        }
        let [x, y, width, height] = order.rect;
        order.rect = [x + shift.x / zoom, y + shift.y / zoom, width, height];
    }
    let Order { dots, rect, .. } = order;
    let (hotkey, flags) = (order.format.hotkey, order.format.flags);
    let drawn = set_text(ctx, API, &order, |text, size, setting| {
        if hotkey == SHOWS_HOTKEY && text.signs.contains(&Sign::Mark) {
            return Err(GdiplusCase::UnderlinedHotkey);
        }
        text.drawn(size, setting, dots)
    })?;
    let figure = match drawn {
        Ok(Some(figure)) => figure,
        Ok(None) => return Ok(Status::Ok.reply()),
        Err(status) => return Ok(status.reply()),
    };
    let Brush::Solid { color } = brush else { return Err(unsupported(API, GdiplusCase::PatternedText)) };
    let clip = if flags & NO_CLIP == 0 { clipped(rect.map(|value| value * dots)) } else { [None; 2] };
    print(ctx, API, &graphics, &Print { figure, color, clip })
}

/// 画素の長方形 `rect` の外を描かない、画素の [列, 行] の範囲。
///
/// # 契約
/// - 後: 正の幅か高さの向きだけ、両端の [`first_pixel`] の範囲 @test(sake::guests gdipstr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形はゲストの値でどの値でも
fn clipped([left, top, width, height]: [Real; 4]) -> [Option<(i64, i64)>; 2] {
    [(left, width), (top, height)].map(|(from, length)| {
        Real::ZERO.below(length).then(|| (i64::from(first_pixel(from)), i64::from(first_pixel(from + length))))
    })
}
