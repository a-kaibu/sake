//! 一つ分ずつの並びを、描く行に分ける。

use super::{Refusal, TabStep};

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
    /// 終わりの空白とタブを除いた幅。折り返した行を中央に寄せる位置はこの幅で決め、並びの終わりと改行の行は全体の幅にする (guest/wrapalign.golden)。
    pub ink: i32,
    /// 下線。
    pub mark: Option<Underline>,
}

/// 空白。
const SPACE: u16 = 0x20;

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
    /// DT_EXPANDTABS の無いタブ。何も描かず、幅も無い。
    Gap,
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
            Laid::Gap => {}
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
                if letter != SPACE {
                    self.line.ink = self.line.width;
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
