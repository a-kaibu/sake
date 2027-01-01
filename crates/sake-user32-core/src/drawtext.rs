//! 字の並びを行に分け、大きさを測り、描く所に置く計算 (DrawTextW・DrawTextA)。
//!
//! 808 の日本語版 Windows で測った規則は `sake-user32` の `drawtext` にある。文字の幅はゲストの DC の書体から呼ぶ側が渡す。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent};
use sake_raster::gdi::region::Area;

pub mod wrap;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// DT_VCENTER | DT_EXPANDTABS。
const CAPTION: u32 = 0x44;
/// 基線と下線の間の行。
const UNDERLINE: i64 = 1;

/// 断る理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 32 ビットに収まらない大きさ。
    TooLong,
    /// 文字の前でない印か、二つ目の印。
    UnmeasuredMark,
    /// 折り返しを測っていない文字。
    UnmeasuredWrapLetter,
    /// 使う幅に入らない行の頭の空白かタブ。
    UnmeasuredWrapBlank,
}

/// 並びの頭の一つ分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    /// 行の終わり。
    Break,
    /// タブ。
    Tab,
    /// 幅の無い下線の印。
    Mark,
    /// 文字。
    Letter(u16),
}

/// 頭の文字 `first` と次の文字 `second` から始まる並びの初めの一つ分と、その文字の数。
///
/// # 契約
/// - 後: CR と LF は違う方が続けば二文字で一つの行の終わり。`marks` なら `&&` は二文字で一つの `&`、他の `&` は印。タブと他の文字は一文字 @kani(user_draw_text_piece)
#[must_use]
#[flux_rs::spec(fn(u16, Option<u16>, bool) -> (Piece, usize))]
pub fn piece(first: u16, second: Option<u16>, marks: bool) -> (Piece, usize) {
    let after = second.absent(Absent::PastEnd, 0);
    match first {
        0x0D => (Piece::Break, if after == 0x0A { 2 } else { 1 }),
        0x0A => (Piece::Break, if after == 0x0D { 2 } else { 1 }),
        0x09 => (Piece::Tab, 1),
        0x26 if marks && after == 0x26 => (Piece::Letter(0x26), 2),
        0x26 if marks => (Piece::Mark, 1),
        letter => (Piece::Letter(letter), 1),
    }
}

/// 並び `text` の頭から順の一つ分。
pub fn pieces(text: &[u16], marks: bool) -> impl Iterator<Item = Piece> + '_ {
    let mut rest = text;
    std::iter::from_fn(move || {
        let (&first, after) = rest.split_first()?;
        let (next, taken) = piece(first, after.first().copied(), marks);
        rest = rest.get(taken..).absent_default(Absent::PastEnd);
        Some(next)
    })
}

/// タブの間隔。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabStep(i32);

impl TabStep {
    /// 平均の文字の幅 (tmAveCharWidth) が `average` の書体のタブの間隔 (8 倍)。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 8 倍 @test(the_tab_step_is_eight_letters)
    #[must_use]
    pub const fn of(average: i32) -> Option<TabStep> {
        match average.checked_mul(8) {
            Some(step) => Some(TabStep(step)),
            None => None,
        }
    }

    /// `pixels` 画素ごとのタブの間隔。
    #[must_use]
    pub const fn pixels(pixels: i32) -> TabStep {
        TabStep(pixels)
    }

    /// 行の頭から `at` 画素の所のタブの行き先。
    ///
    /// # 契約
    /// - 拒む: `at` が負か間隔が正でないか 32 ビットに収まらなければ `None`
    /// - 後: `at` より大きい最小の間隔の倍数 @kani(user_draw_text_tab)
    #[must_use]
    pub const fn after(self, at: i32) -> Option<i32> {
        let step = self.0;
        if at < 0 || step <= 0 {
            return None;
        }
        match at.checked_rem(step) {
            Some(past) => match step.checked_sub(past) {
                Some(rest) => at.checked_add(rest),
                None => None,
            },
            None => None,
        }
    }
}

/// 詰めをかける単位の、続く文字の並び。行の終わりとタブで分け、下線の印では分けない。
///
/// # 契約
/// - 後: 並びの文字を順につなぐと、全ての文字 @test(kerning_runs_keep_every_letter)
#[must_use]
pub fn kerning_runs(text: impl Iterator<Item = Piece>) -> Vec<Vec<u16>> {
    let (mut runs, mut run) = (Vec::new(), Vec::new());
    for next in text {
        match next {
            Piece::Letter(letter) => run.push(letter),
            Piece::Mark => {}
            Piece::Break | Piece::Tab => runs.push(core::mem::take(&mut run)),
        }
    }
    runs.push(run);
    runs
}

/// 幅の決まった一つ分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advance {
    /// 行の終わり。
    Break,
    /// タブ。
    Tab,
    /// 幅の無い印。
    Mark,
    /// 幅を持つ文字。
    Letter(i32),
}

/// 測った並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Measured {
    /// 一番長い行の幅。
    pub width: i32,
    /// 行の数 × 文字の列の高さ。
    pub height: i32,
    /// 行の終わりの他の文字があるか。
    pub drawn: bool,
}

/// 並びを一つ分ずつ足して測る。
#[derive(Clone, Copy, Debug)]
pub struct Measuring {
    /// 文字の列の高さ。
    line: i32,
    /// タブの間隔。
    step: TabStep,
    /// 今の行の幅。
    across: i32,
    /// ここまでの大きさ。
    found: Measured,
}

impl Measuring {
    /// 高さ `line` の行とタブの間隔 `step` で測り始める。
    #[must_use]
    pub const fn new(line: i32, step: TabStep) -> Measuring {
        Measuring { line, step, across: 0, found: Measured { width: 0, height: line, drawn: false } }
    }

    /// 一つ分を足す。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 行の終わりは高さを一行足し、他は行の幅を進めて一番長い幅を覚える @test(measuring_takes_the_longest_line)
    #[must_use]
    pub fn put(&mut self, next: Advance) -> Option<()> {
        self.across = match next {
            Advance::Break => {
                self.found.height = self.found.height.checked_add(self.line)?;
                0
            }
            Advance::Tab => self.step.after(self.across)?,
            Advance::Mark => self.across,
            Advance::Letter(width) => self.across.checked_add(width)?,
        };
        self.found.drawn |= next != Advance::Break;
        self.found.width = self.found.width.max(self.across);
        Some(())
    }

    /// ここまでに測った大きさ。
    #[must_use]
    pub const fn found(&self) -> Measured {
        self.found
    }
}

/// 一行の中の、続く文字の並び。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// 行の頭からの位置。
    pub at: i64,
    /// 文字。
    pub letters: Vec<u16>,
}

/// 下線の、行の頭からの位置と幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Underline {
    /// 行の頭からの位置。
    pub at: i64,
    /// 幅。
    pub width: i64,
}

/// 描く行。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// 続く文字の並び (タブで分かれる)。
    pub runs: Vec<Run>,
    /// 幅。
    pub width: i32,
    /// 下線。
    pub mark: Option<Underline>,
}

/// 次の文字の下線の印の覚え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Marking {
    /// 印はまだ無い。
    None,
    /// 次の文字に下線を引く。
    Next,
    /// 下線を引き終えた。
    Done,
}

/// 並びを一つ分ずつ行に分ける。
#[derive(Debug)]
pub struct Lines {
    /// タブの間隔。
    step: TabStep,
    /// 終わった行。
    done: Vec<Line>,
    /// 作っている行。
    line: Line,
    /// 最後の文字の並びに続けて書けるか。
    open: bool,
    /// 下線の印。
    marking: Marking,
}

/// 行に足す一つ分。文字は幅を持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Laid {
    /// 行の終わり。
    Break,
    /// タブ。
    Tab,
    /// 下線の印。
    Mark,
    /// 文字と幅。
    Letter {
        /// 文字。
        letter: u16,
        /// 幅。
        width: i32,
        /// 次の字との詰め幅。0 でなければ、次の字は別の並びで描く。
        kern: i32,
    },
}

impl Lines {
    /// タブの間隔 `step` で分け始める。
    #[must_use]
    pub fn new(step: TabStep) -> Lines {
        Lines { step, done: Vec::new(), line: Line::default(), open: false, marking: Marking::None }
    }

    /// 一つ分を足す。
    ///
    /// # 契約
    /// - 拒む: 印の直後が文字でないか二つ目の印の後は `UnmeasuredMark`、32 ビットに収まらない幅は `TooLong`
    /// - 後: 行の終わりで行を閉じ、タブで並びを分け、印の次の文字の下に下線を覚える @test(the_lines_keep_the_letters_and_the_underline)
    pub fn put(&mut self, next: Laid) -> Result<(), Refusal> {
        if self.marking == Marking::Next && !matches!(next, Laid::Letter { .. }) {
            return Err(Refusal::UnmeasuredMark);
        }
        match next {
            Laid::Break => {
                self.done.push(core::mem::take(&mut self.line));
                self.open = false;
            }
            Laid::Tab => {
                self.line.width = self.step.after(self.line.width).ok_or(Refusal::TooLong)?;
                self.open = false;
            }
            Laid::Mark => {
                if self.marking != Marking::None {
                    return Err(Refusal::UnmeasuredMark);
                }
                self.marking = Marking::Next;
            }
            Laid::Letter { letter, width, kern } => {
                let width = width.checked_add(kern).ok_or(Refusal::TooLong)?;
                let from = self.line.width;
                self.line.width = from.checked_add(width).ok_or(Refusal::TooLong)?;
                if self.marking == Marking::Next {
                    self.line.mark = Some(Underline { at: i64::from(from), width: i64::from(width) });
                    self.marking = Marking::Done;
                }
                match self.line.runs.last_mut() {
                    Some(run) if self.open => run.letters.push(letter),
                    _ => self.line.runs.push(Run { at: i64::from(from), letters: vec![letter] }),
                }
                self.open = kern == 0;
            }
        }
        Ok(())
    }

    /// 上から順の行。
    ///
    /// # 契約
    /// - 拒む: 印で終わる並びは `UnmeasuredMark`
    /// - 後: 作りかけの行も足す @test(the_lines_keep_the_letters_and_the_underline)
    pub fn finish(mut self) -> Result<Vec<Line>, Refusal> {
        if self.marking == Marking::Next {
            return Err(Refusal::UnmeasuredMark);
        }
        self.done.push(self.line);
        Ok(self.done)
    }
}

/// 行の揃え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// DT_LEFT。
    Left,
    /// DT_CENTER。
    Center,
    /// DT_RIGHT。
    Right,
}

impl Align {
    /// 旗 `flags` の揃え方。
    ///
    /// # 契約
    /// - 拒む: 測った三つの他の旗は `None`
    /// - 後: DT_VCENTER | DT_EXPANDTABS の他のビットが 0 なら左、1 なら中央、2 なら右 @kani(user_caption_align)
    #[must_use]
    pub const fn of(flags: u32) -> Option<Align> {
        match flags ^ CAPTION {
            0 => Some(Align::Left),
            1 => Some(Align::Center),
            2 => Some(Align::Right),
            _ => None,
        }
    }

    /// 長方形 `room` の中の、幅 `width` の行の始まり。
    ///
    /// # 契約
    /// - 後: 左は左端、右は右端から幅を引いた所、中央は残りの幅の半分 (負でも小さい方へ丸める) だけ左端から右 @kani(user_caption_start)
    #[must_use]
    pub const fn start(self, room: Area, width: i64) -> i64 {
        let spare = room.right.saturating_sub(room.left).saturating_sub(width);
        match self {
            Align::Left => room.left,
            Align::Center => room.left.saturating_add(spare >> 1),
            Align::Right => room.left.saturating_add(spare),
        }
    }
}

/// 書体の行の高さと、行の上端から基線まで。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    /// 行の高さ。
    pub height: i64,
    /// 行の上端から基線まで。
    pub ascent: i64,
}

/// 描くもの一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape<'a> {
    /// 左上 (`at`) から書く文字。
    Text {
        /// 左上。
        at: Point<i64>,
        /// 文字。
        letters: &'a [u16],
    },
    /// 塗る下線。
    Underline(Area),
}

/// 長方形 `room` に描く `lines` の絵。
///
/// # 契約
/// - 後: 行を高さずつ下へ置き、揃え方の位置から文字を書き、下線は基線の一行下の 1 行 @test(the_caption_places_each_line)
#[must_use]
pub fn placed(lines: &[Line], room: Area, align: Align, Metrics { height, ascent }: Metrics) -> Vec<Shape<'_>> {
    let (mut shapes, mut top) = (Vec::new(), room.top);
    for line in lines {
        let from = align.start(room, i64::from(line.width));
        for run in &line.runs {
            shapes.push(Shape::Text { at: Point { x: from.saturating_add(run.at), y: top }, letters: &run.letters });
        }
        if let Some(Underline { at, width }) = line.mark {
            let (left, row) = (from.saturating_add(at), top.saturating_add(ascent).saturating_add(UNDERLINE));
            shapes.push(Shape::Underline(Area { left, top: row, right: left.saturating_add(width), bottom: row.saturating_add(1) }));
        }
        top = top.saturating_add(height);
    }
    shapes
}
