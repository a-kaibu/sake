//! 行への割り付けと、下線と取り消し線。

use crate::cases::GdiplusCase;
use sake_gdiplus_rules::Point;
use crate::paint::print::Rule;
use crate::text::ELLIPSIS;
use crate::text::Laid;
use crate::text::PATH;
use crate::text::STOP;
use crate::text::NO_WRAP;
use crate::text::Sign;
use crate::text::TRAILING;
use crate::text::Text;
use sake_gdiplus_rules::decoration::Mark;
use sake_gdiplus_rules::decoration::Metric;
use sake_gdiplus_rules::decoration::mark;
use sake_gdiplus_rules::decoration::ruled;
use sake_gdiplus_rules::ranges::Row;
use sake_gdiplus_rules::text::SPACE;
use sake_gdiplus_rules::text::layout::Role;
use sake_gdiplus_rules::text::measure::Advanced;
use sake_gdiplus_rules::text::measure::Widths;
use sake_gdiplus_rules::text::place::Across;
use sake_gdiplus_rules::text::place::Along;
use sake_gdiplus_rules::text::place::Column;
use sake_gdiplus_rules::text::place::Indent;
use sake_gdiplus_rules::text::place::Snapped;
use sake_gdiplus_rules::text::place::Stack;
use sake_gdiplus_rules::text::place::Tail;
use sake_gdiplus_rules::text::place::Under;
use sake_gdiplus_rules::text::scripts::Kind;
use sake_gdiplus_rules::text::scripts::script_of;
use sake_vector::real::Real;
use super::Line;
use super::Lines;
use super::Run;
use super::SHOWS_HOTKEY;
use super::Spot;
use sake_num::Absent;
use sake_num::OrAbsent as _;

impl Text<'_> {
    /// 字 `sign` のグリフ。
    ///
    /// # 契約
    /// - 拒む: 面に無い字なら `AbsentGlyph`
    /// - 後: 印の後ろの空白は空白のグリフ、印には無い @test(sake::guests gdipstr::the_default_host_matches_windows)
    pub(super) fn shape(&self, sign: Sign) -> Result<Option<u16>, GdiplusCase> {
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
    pub(super) fn single(&self, [left, top]: [Real; 2], widths: &[i32], dots: Real) -> Result<Line, GdiplusCase> {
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
    pub(super) fn starts(sign: Sign, open: Kind) -> Result<Option<Kind>, GdiplusCase> {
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
    pub(super) fn stacked(&self, top: Real, laid: &Laid, dots: Real) -> Result<Vec<Line>, GdiplusCase> {
        let fineness = self.ruler.fineness();
        let [left, ..] = self.place.rect;
        let stack = Stack { top, fineness, dots, above: self.ruler.world(i32::from(self.ruler.cells.ascent)), line: self.ruler.line() };
        let column = Column { left, fineness, dots, from: 0 };
        let mut down = self.ruler.lowered(laid.lines.len(), self.place).ok_or(GdiplusCase::OversizedText)?;
        let mut lines = Vec::new();
        for shown in &laid.lines {
            // 道の削り方は点を行の中ほどに置く。
            if shown.dotted && self.format.trimming == PATH {
                return Err(GdiplusCase::DottedLine);
            }
            let dotted = shown.dotted;
            let shift = self.ruler.shift(shown.drawn, self.place).ok_or(GdiplusCase::OversizedText)?;
            let column = column.indented(Indent { shift, margins: self.ruler.margins() });
            let across = |x: i64| column.across(x).ok_or(GdiplusCase::OversizedText);
            let mut x = 0_i64;
            // 空白でない最後の字の次の位置。
            let mut inked = 0_i64;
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
                if letter.role != Role::Space {
                    inked = after;
                }
                x = after;
            }
            if dotted {
                end = Some(self.dotted(&mut runs, &mut open, (shown.end, inked), across)?);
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

    /// 削った行の終わりの位置 `x` (測る細かさ) に点を置き、点のある並びの番号を返す。`at` は点の前の字の次の番号。
    ///
    /// # 契約
    /// - 拒む: 点の字が面に無ければ `AbsentGlyph`、長さが大き過ぎれば `OversizedText`
    /// - 後: `…` が一つ、無ければ `.` が三つ @test(sake::guests gdipdot::the_default_host_matches_windows)
    /// - 失敗: 変えうる runs, open — 途中で断ると足した分が残る
    fn dotted(&self, runs: &mut Vec<Run>, open: &mut Kind, (at, mut x): (usize, i64), across: impl Fn(i64) -> Result<Real, GdiplusCase>) -> Result<usize, GdiplusCase> {
        let (unit, count) = if self.found(ELLIPSIS).is_ok() { (ELLIPSIS, 1_u8) } else { (STOP, 3) };
        let glyph = self.found(unit)?;
        let (advance, untracked) = self.piece(unit)?;
        *open = Self::starts(Sign::Plain(unit), *open)?.absent(Absent::Unset, *open);
        runs.push(Run { start: across(x)?, ruled: None, spots: Vec::new(), first: false, last: false });
        for _ in 0..count {
            if let Some(run) = runs.last_mut() {
                run.spots.push(Spot { at, glyph, x: across(x)?, width: advance, untracked });
            }
            x = x.checked_add(advance).ok_or(GdiplusCase::OversizedText)?;
        }
        runs.len().checked_sub(1).ok_or(GdiplusCase::OversizedText)
    }

    /// 基線 `base` の並びの、`from` から `to` までに引く線。`dots` は描く先の長さ 1 の画素の数。
    ///
    pub(super) fn lined(&self, marks: [Option<Mark>; 2], base: Real, ends: [Real; 2], dots: Real) -> Vec<Rule> {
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
    pub(super) fn accessed(&self, line: &Line, run: &Run, lines: &Lines, dots: Real) -> Vec<Rule> {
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
}
