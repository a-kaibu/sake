//! GDI+ の文章を描く関数。
//!
//! 字の位置は二つの決め方がある。命令を実行しない白黒 (SingleBitPerPixel) と 16 の標本 (AntiAlias) は、測った幅の位置を画素か画素の 1/4 に
//! 丸めて置く。他は、同じ種類の字の並び ([`scripts`](super::scripts)) ごとに始まりを画素に丸め、命令の決めた送り幅を、測った幅に合わせて
//! 詰めるか広げて ([`spread`](super::spread)) 足していく。等幅の書体だけは、字ごとに測った位置を画素に丸める。

use sake_gdiplus_rules::page::Shift;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, GpBrush, GpFont, GpFormat, GpGraphics};
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake_gdi32::text::letter::{ACROSS, Depth, FINE, POINT, Row as Strip, Sized, Stamp, plate};
use crate::Gdiplus;
use crate::brush::Brush;
use crate::objects::{self, Point};
use crate::paint::print::{Figure, Print, Rule, print};
use crate::status::{Answer, Status};
use sake_gdiplus_rules::text::fit::{self, Design, Lengths, Letter, Room, Advances, Side, Strung, clipped, pixel, sampled};
use sake_gdiplus_rules::text::SPACE;
use sake_gdiplus_rules::text::pace::{Paced, Parts, Scaled, Sides, Steps, Walk, Walked, nominal, slid};
use sake_gdiplus_rules::text::place::{Across, Along, Column, Indent, Snapped, Stack, Tail, Under};
use sake_gdiplus_rules::text::layout::Role;
use sake_gdiplus_rules::text::measure::{Advanced, Size, Widths, whole};
use sake_gdiplus_rules::text::scripts::{Kind, script_of};
use sake_gdiplus_rules::text::spread::{Cell, Fit, Fitted, LEAST, Scale, Slack, fit_summed, inner, leading, settled};
use crate::text::{Hint, Laid, NO_CLIP, NO_WRAP, Order, Setting, Sign, TRAILING, MARK, Text, order_of, set_text};
use sake_vector::real::Real;
use sake_gdiplus_rules::bounds::PerUnit;
use sake_gdiplus_rules::paint::mix::Compose;
use sake_gdiplus_rules::text::copied::{Cell as Boxed, Edges, misread};
use sake_gdiplus_rules::decoration::{LaidRun, Mark, Metric, mark, ruled, snapped};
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

/// gdi32 の墨の端の数え方と、詰め方の計算の数え方は同じ。
const _: () = assert!(POINT == fit::POINTS_PER_PIXEL);
/// 6。余白と、詰めた空白の一番狭い幅は em の 1/6。
const SIXTH: i32 = 6;
/// PANOSE の bProportion の、等幅 (PAN_PROP_MONOSPACED)。
const MONOSPACED: u8 = 9;
/// アクセス キーの下線を引く (HotkeyPrefixShow)。
const SHOWS_HOTKEY: u32 = 1;

/// [`SIXTH`] の実数。
const SIXTHS: Real = Real::from_bits(0x40c0_0000);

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

/// SourceCopy の下で、白黒の一字の覆いの行 `rows` (同じ幅の箱) を Windows の書く画素に直したもの。
///
/// # 契約
/// - 後: 塗る画素は [`misread`] の画素 @test(sake::guests gdipmodet::the_default_host_matches_windows)
///
/// 篩型で絞らない: 行はどの値でも
fn copied(rows: Vec<Strip>) -> Vec<Strip> {
    let covered: Vec<Vec<bool>> = rows.iter().map(|row| row.depths.iter().map(|depth| *depth != Depth::Of16(0)).collect()).collect();
    let paint = |set: bool| if set { Depth::Whole } else { Depth::Of16(0) };
    rows.into_iter().zip(misread(&covered)).map(|(row, read)| Strip { depths: read.into_iter().map(paint).collect(), ..row }).collect()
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
        let scale = Across { left, dots }.moved(self.ruler.margin());
        let across = |units: Along| scale.at(self.ruler.world(units.0));
        let mut sum = Along::default();
        let mut spots = Vec::new();
        let mut ruled = (0, across(sum));
        for (at, (sign, width)) in self.signs.iter().zip(widths).enumerate() {
            if let Some(glyph) = self.shape(*sign)? {
                spots.push(Spot { at, glyph, x: across(sum), width: i64::from(*width), untracked: i64::from(*width) });
            }
            sum = sum.past(*width);
            if *sign != Sign::Plain(SPACE) || self.has(TRAILING) {
                ruled = (spots.len(), across(sum));
            }
        }
        let base = Snapped { top, dots }.base(self.ruler.world(i32::from(self.ruler.cells.ascent)));
        Ok(Line { row: None, base, runs: vec![Run { start: across(Along::default()), ruled: Some(ruled), spots, first: true, last: true }] })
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
        let stack = Stack { top, fineness, dots, above: self.ruler.world(i32::from(self.ruler.cells.ascent)), line: self.ruler.line() };
        let column = Column { left, fineness, dots, from: 0 };
        let mut down = self.ruler.lowered(laid.lines.len(), self.place).ok_or(GdiplusCase::OversizedText)?;
        let mut lines = Vec::new();
        for shown in &laid.lines {
            if shown.dotted {
                return Err(GdiplusCase::DottedLine);
            }
            let shift = self.ruler.shift(shown.width, self.place).ok_or(GdiplusCase::OversizedText)?;
            let column = column.indented(Indent { shift, margins: self.ruler.margins() });
            let across = |x: i64| column.across(x).ok_or(GdiplusCase::OversizedText);
            let mut x = 0_i64;
            let mut runs = vec![Run { start: across(0)?, ruled: None, spots: Vec::new(), first: true, last: false }];
            let mut open = Kind::Latin;
            // 行の終わりの空白でない字のある、終わりの並びの番号。
            let mut end = None;
            let shown_width = shown.width;
            let shown = shown.start..shown.end;
            let letters = laid.letters.iter().take(shown.end).skip(shown.start);
            let ruled = ruled(letters.map(|letter| letter.role == Role::Space));
            // 改行の字は行の終わりの後ろ。
            let breaks = laid.letters.iter().take(shown.end).skip(shown.start).rev().take_while(|letter| matches!(letter.role, Role::Feed | Role::Hidden)).count();
            let stops = Tail { ruled, breaks }.stops(&shown);
            let mut edges = Vec::new();
            for (at, (letter, sign)) in laid.letters.iter().zip(self.signs).enumerate().take(shown.end).skip(shown.start) {
                let after = laid.tabs.step(x, letter);
                if at < stops.printed {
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
                            if at < stops.ruled {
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
            let base = stack.base(down);
            // 行の終わりの番号の境は、行の幅の右の端。折り返しや改行の前の行末の空白は幅に無い。
            // 折り返さずに文章の途中で切れた行は、切れ目の空白も境の内。
            let cut = self.has(NO_WRAP) && breaks == 0 && shown.end < laid.letters.len();
            edges.push(across(if cut { x } else { shown_width })?);
            let (upper, lower) = stack.edges(down);
            let row = Row { start: shown.start, edges, top: upper, bottom: lower };
            lines.push(Line { row: Some(row), base, runs });
            down = stack.next(down).ok_or(GdiplusCase::OversizedText)?;
        }
        Ok(lines)
    }

    /// 基線 `base` の並びの、`from` から `to` までに引く線。`dots` は描く先の長さ 1 の画素の数。
    ///
    fn lined(&self, marks: [Option<Mark>; 2], base: Real, ends: [Real; 2], dots: Real) -> Vec<Rule> {
        let mut rules = Vec::new();
        for Mark { down, width } in marks.into_iter().flatten() {
            let under = Under { base, dots };
            let y = under.level(self.ruler.world(down));
            rules.push(Rule { ends: ends.map(|x| Point { x, y }), width: under.width(self.ruler.world(width)) });
        }
        rules
    }

    /// アクセス キーの下線。下線を引く並べ方でなければ無い。
    ///
    /// # 契約
    /// - 後: `&` の次の字ごとに、測った位置から測った幅の所まで、書体の下線の寸法の線 @test(sake::guests gdiphk::the_default_host_matches_windows) @test(sake::guests gdiphkb::the_default_host_matches_windows)
    fn accessed(&self, line: &Line, run: &Run, lines: &Lines, dots: Real) -> Vec<Rule> {
        if self.format.hotkey != SHOWS_HOTKEY {
            return Vec::new();
        }
        let [above, thickness] = self.font.1.outline.underline;
        let underline = mark(true, Metric { above, thickness });
        let marked = |spot: &Spot| spot.at.checked_sub(1).and_then(|at| self.signs.get(at)) == Some(&Sign::Mark);
        let widths = match lines {
            Lines::Single(_) => Widths::Designed,
            Lines::Stacked(_) => Widths::Laid,
        };
        let mut rules = Vec::new();
        for spot in &run.spots {
            if marked(spot) {
                let end = self.ruler.ahead(spot.x, Advanced { width: spot.width, widths, dots });
                rules.extend(self.lined([underline, None], line.base, [spot.x, end], dots));
            }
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
    fn drawn(&self, size: Size, setting: Setting, dots: Real, compose: Compose) -> Result<Figure, GdiplusCase> {
        let (lines, mut molds, em, down) = self.molded(size, setting, dots)?;
        let (style, sized) = (molds.style, molds.sized);
        let (quarter, sixth) = (Steps { per: Real::from_int(FINE) }, Steps { per: SIXTHS });
        let (mut rows, mut rules) = (Vec::new(), Vec::new());
        let mut cells = Vec::new();
        let mut runs = 0_usize;
        for line in lines.each() {
            let base = match (&lines, style) {
                (Lines::Single(_), Style::Gray) => Parts(i64::from(FINE)).split(down).pixel,
                (Lines::Single(_) | Lines::Stacked(_), _) => pixel(line.base),
            };
            for run in &line.runs {
                runs = runs.saturating_add(1);
                let mut letters: Vec<Vec<Strip>> = Vec::new();
                let mut span = run.ruled.map(|(_, stop)| (line.base, [run.start, stop]));
                match style {
                    Style::Fine => {
                        for spot in &run.spots {
                            letters.push(sized.fine(spot.glyph, (quarter.of(spot.x), quarter.of(line.base))).ok_or(GdiplusCase::UndrawableLetter)?);
                        }
                    }
                    Style::Bare => {
                        for spot in &run.spots {
                            let shape = sized.bare(spot.glyph).ok_or(GdiplusCase::UndrawableLetter)?;
                            letters.push(shape.iter().map(|row| row.moved(pixel(spot.x), base)).collect());
                        }
                    }
                    Style::Split => {
                        for spot in &run.spots {
                            let at = Parts(ACROSS).split(sixth.of(spot.x));
                            let shape = sized.colored(spot.glyph, at.part).ok_or(GdiplusCase::UndrawableLetter)?;
                            letters.push(shape.rows.iter().map(|row| row.moved(at.pixel, base)).collect());
                        }
                    }
                    Style::Solid | Style::Gray | Style::Color => {
                        let parts = Parts(i64::from(style.parts()));
                        let places = if self.is_fixed() {
                            run.spots.iter().map(|spot| pixel(spot.x)).collect()
                        } else {
                            let (Strung { places, ends }, base) = self.arrange(&lines, line, run, &mut molds, (em, dots))?;
                            span = ends.map(|ends| (base, ends)).or(span.filter(|_| run.spots.is_empty()));
                            places
                        };
                        for (spot, place) in run.spots.iter().zip(places) {
                            let at = parts.split(place);
                            let rows = &molds.stamp((spot.glyph, at.part))?.rows;
                            letters.push(rows.iter().map(|row| row.moved(at.pixel, base)).collect());
                        }
                    }
                }
                match compose {
                    Compose::Over => rows.extend(plate(&letters.concat()).ok_or(GdiplusCase::OversizedText)?),
                    Compose::Copy => {
                        for letter in &letters {
                            let boxed = plate(letter).ok_or(GdiplusCase::OversizedText)?;
                            if matches!(style, Style::Solid | Style::Bare) {
                                rows.extend(copied(boxed));
                            } else {
                                let cell = boxed.first().zip(boxed.last()).map(|(top, bottom)| Edges { left: top.left, width: top.depths.len(), top: top.row, bottom: bottom.row }.cell());
                                cells.extend(boxed.iter().map(|_| cell.clone().map(|cell| Boxed { run: runs, cell })));
                                rows.extend(boxed);
                            }
                        }
                    }
                }
                if let Some((base, ends)) = span {
                    rules.extend(self.lined(self.marks, base, ends, dots));
                }
                rules.extend(self.accessed(line, run, &lines, dots));
            }
        }
        Ok(Figure { rows, rules, smooth: self.hint == Hint::Fine, cells })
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
                        let parts = Parts(i64::from(molds.style.parts()));
                        if let Some(edge) = row.edge_mut(spot.at) {
                            *edge = parts.length(place).ok_or(GdiplusCase::OversizedText)?;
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
        let scaled = Scaled { size: self.ruler.size, dots };
        let em = scaled.em();
        let sized = |em: Real| {
            let ppem = u32::try_from(whole(em)).ok().filter(|ppem| (SMALLEST..=LARGEST).contains(ppem)).ok_or(GdiplusCase::UnmeasuredLetterSize)?;
            Ok(Sized { file: self.font.0, face: self.font.1, ppem, bold: self.bold, slanted: self.slanted })
        };
        let (paced, sized) = (sized(em)?, sized(scaled.hinted())?);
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
        let quarter = Steps { per: Real::from_int(FINE) };
        // 字を足すだけの行の灰色の字は、縦だけ画素より細かく置く。
        let (paced, down) = match (&lines, style) {
            (Lines::Single(line), Style::Gray) => (sized, quarter.of(line.base)),
            (Lines::Single(_), _) => (sized, 0),
            (Lines::Stacked(_), _) => (paced, 0),
        };
        let molds = Molds { sized, down: Parts(i64::from(FINE)).split(down).part, paced, style, held: BTreeMap::new() };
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
        let spots = run.spots.get(inner(cells)).absent_default(Absent::PastEnd);
        Ok(fit::tail(Self::letters(spots, molds)?))
    }

    /// 字 `spots` の形の寸法。
    ///
    /// # 契約
    /// - 拒む: [`Molds::stamp`] の拒むもの
    /// - 後: 字ごとの送り幅と墨の端 @test(sake::guests gdiptail::the_default_host_matches_windows)
    /// - 変える: molds
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    fn letters(spots: &[Spot], molds: &mut Molds<'_>) -> Result<Vec<Letter>, GdiplusCase> {
        let mut letters = Vec::with_capacity(spots.len());
        for spot in spots {
            let stamp = molds.stamp((spot.glyph, 0))?;
            letters.push(Letter { step: stamp.step, edge: stamp.edge, near: stamp.near });
        }
        Ok(letters)
    }

    /// 字を足すだけの行の字 `spots` (両端の空白を除く) の、詰め方を決める値。`em` は em の画素の数。
    ///
    /// # 契約
    /// - 拒む: 端の字の墨が余白より外へはみ出せば `OverhangingLetter`、[`Text::letters`] の拒むもの
    /// - 後: 寄せる側の余白の画素の数に、はみ出しを足した数まで詰めずに吸う。中央はその小さい方の 2 倍
    ///   @test(sake::guests gdiptail::the_default_host_matches_windows) @test(sake::guests gdippace::the_default_host_matches_windows)
    /// - 変える: molds
    /// - 失敗: 変えうる molds — 形を覚えるだけで、答えは変わらない
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    fn fit(&self, spots: &[Spot], molds: &mut Molds<'_>, em: Real) -> Result<(Fit, bool), GdiplusCase> {
        let paced = Paced { em, typographic: self.ruler.typographic };
        let (upm, scale) = (i64::from(self.ruler.cells.em), paced.scale(self.ruler.cells.em));
        // 端の字の墨が送り幅の内に残す画素の 1/16 の数。はみ出せば負。
        let letters = Self::letters(spots, molds)?;
        let design = Design { upm, scale, ppem: molds.paced.ppem };
        let mut backward = letters.clone();
        backward.reverse();
        let [left, right] = [design.reach(Side::Left, letters), design.reach(Side::Right, backward)];
        let beyond = |reach: i64| paced.beyond(reach).ok_or(GdiplusCase::OversizedText);
        let beyond = beyond(left)? || beyond(right)?;
        let limit = Sides { left: paced.room(left), right: paced.room(right) }.limit(self.place.align);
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
        let lengths = Lengths { ruler: &self.ruler, dots };
        let (mut fit, beyond) = self.fit(run.spots.get(inner(&cells)).absent_default(Absent::PastEnd), molds, em)?;
        if beyond {
            let width = nominal(&cells);
            let margin = Paced { em, typographic: self.ruler.typographic }.margin_pixels();
            let past = Self::tail(run, &cells, molds)?;
            let width = lengths.pixels(width).ok_or(GdiplusCase::OversizedText)?;
            let room = Room { ppem: molds.sized.ppem, em }.of(width, past);
            fit.room = Some(room.ok_or(GdiplusCase::OversizedText)?.saturating_add(margin));
        }
        let Fitted { widths, absorbed } = fit_summed(&cells, fit);
        let slid = slid(i32::try_from(absorbed).map_err(|_| GdiplusCase::OversizedText)?, self.place.align);
        let row = Advances { cells: &cells, widths: &widths, origin: run.start + slid, parts: molds.style.parts() };
        row.strung(lengths).ok_or(GdiplusCase::OversizedText)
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
        let paced = Paced { em, typographic: self.ruler.typographic };
        let slid = paced.length(i64::from(shift)).ok_or(GdiplusCase::OversizedText)?;
        let from = run.start + slid;
        let walk = Walk { pixel: pixel(from), parts: molds.style.parts(), ruled: run.ruled.map(|(count, _)| count).absent(Absent::Unset, 0) };
        let widths = scale.fit_laid(&cells, change);
        let Walked { places, ruled: ruled_width } = walk.walk(scale, &widths).ok_or(GdiplusCase::OversizedText)?;
        let long = |units: i64| paced.length(units).ok_or(GdiplusCase::OversizedText);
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

/// `GdipDrawString(描く先, 文章, 長さ, フォント, 長方形, 並べ方, 筆)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`set_text`] と [`Text::drawn`] と [`print`] の拒むもの、太らせる字か傾ける字で描き方が実測と合わないものなら `DecoratedText`、
///   アクセス キーの下線を、送り幅の一定でない書体・手前に寄せない文章・`&&` のある文章に引くなら `UnderlinedHotkey`、一色でない筆なら `PatternedText`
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
    // SourceCopy の下では、システムの決める字と ClearType は描けない (guest/gdipmodeb.golden)
    let compose = Compose::of(graphics.mode);
    if compose == Compose::Copy && matches!(graphics.hint, 0 | 5) {
        return Ok(Status::InvalidParameter.reply());
    }
    // 画素で整数になる移動は長方形の左上に足すのと同じ (guest/gdipshift.golden)。端数のある移動は丸めが違う。
    if let Some((zoom, shift)) = graphics.placing().uniform() {
        let shift = Shift { zoom, by: shift };
        if !shift.whole_pixels(graphics.page.dots()) {
            return Err(unsupported(API, GdiplusCase::TransformedDrawing));
        }
        order.rect = shift.moved(order.rect);
    }
    let Order { dots, rect, .. } = order;
    let (hotkey, flags, align) = (order.format.hotkey, order.format.flags, order.format.align);
    let drawn = set_text(ctx, API, &order, |text, size, setting| {
        // 送り幅の一定でない書体、手前に寄せない文章、`&&` のある文章の下線は、Windows と合っていない
        if hotkey == SHOWS_HOTKEY && text.signs.contains(&Sign::Mark) && (!text.is_fixed() || align != 0 || text.signs.windows(2).any(|pair| pair == [Sign::Mark, Sign::Plain(MARK)])) {
            return Err(GdiplusCase::UnderlinedHotkey);
        }
        text.drawn(size, setting, dots, compose)
    })?;
    let figure = match drawn {
        Ok(Some(figure)) => figure,
        Ok(None) => return Ok(Status::Ok.reply()),
        Err(status) => return Ok(status.reply()),
    };
    let Brush::Solid { color } = brush else { return Err(unsupported(API, GdiplusCase::PatternedText)) };
    let clip = if flags & NO_CLIP == 0 { clipped(PerUnit(dots).scaled(rect)) } else { [None; 2] };
    print(ctx, API, &graphics, &Print { figure, color, clip })
}
