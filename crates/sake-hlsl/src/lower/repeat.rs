//! 繰り返し。

use sake_num::{Absent, OrAbsent as _};
use crate::numbers::small;
use crate::lower::scan::{exits, forks, heavy, holds, pure, reads, returns};
use sake_ordered::BTreeSet;

use sake_shader::preprocess::Place;
use crate::tree::{Binary, Expr, Node, Statement};
use crate::lower::attribute::{Round, Spot};
use crate::lower::code::{Base, Cell, Copies, Step};
use crate::lower::convert::sort_of;
use crate::lower::flow::{Exit, Frame, Hint, Path};
use crate::lower::value::{BEYOND, UNWRITTEN};
use crate::lower::{Lower, Note, Stuck};
mod heads;
mod rounds;

/// 重い命令を持つ、印の無い繰り返しを開く、回数の上限。
const FREE: u32 = 32;
/// 繰り返しを開く、回数の上限。
const FORCED: u32 = 1023;

/// 繰り返しの頭で作る値: 変数の番号と成分、値とその成分。
type Heads = Vec<((usize, usize), (usize, u8))>;

/// 繰り返し1つ。
#[derive(Clone, Copy, Debug)]
pub(super) struct Rounds<'a> {
    /// 回の初めに調べる条件。
    pub(super) test: Option<&'a Expr>,
    /// 回の終わりに調べる条件。
    pub(super) until: Option<&'a Expr>,
    /// 次の回に移る前に計算する式。
    pub(super) step: Option<&'a Expr>,
    /// 中身。
    pub(super) body: &'a Statement,
}

/// 逆の比べ方。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 逆の比べ方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(Binary) -> Option<Binary>)]
const fn opposite(operator: Binary) -> Option<Binary> {
    Some(match operator {
        Binary::Less => Binary::AtLeast,
        Binary::More => Binary::AtMost,
        Binary::AtMost => Binary::More,
        Binary::AtLeast => Binary::Less,
        Binary::Same => Binary::Differ,
        Binary::Differ => Binary::Same,
        Binary::Multiply | Binary::Divide | Binary::Modulo | Binary::Add | Binary::Subtract | Binary::Left | Binary::Right | Binary::And | Binary::Exclusive | Binary::Or | Binary::Both | Binary::Either => return None,
    })
}

/// 繰り返しを1度組み立てた結果。
struct Attempt {
    /// 本当に変わった成分。
    changed: BTreeSet<(usize, usize)>,
    /// 何もしない。
    idle: bool,
    /// 回数が画素ごとに変わるのに、隣の画素との差を使う所。
    steep: Option<Place>,
}

/// 開く時の決まり。
#[derive(Clone, Copy, Debug)]
struct Plan {
    /// 回数の上限。
    limit: u32,
    /// 上限で打ち切る。偽なら、上限を越えれば開かない。
    cut: bool,
}

impl<'a> Lower<'a> {
    /// `saved` に戻す。回数の警告だけは残す。
    ///
    /// # 契約
    /// - 後: `saved` に戻す。回数の警告だけは残す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Self) -> ())]
    fn restore(&mut self, saved: Self) {
        let found: Vec<Note> = core::mem::take(&mut self.notes).into_iter().filter(|note| !note.wrong && note.code == "X3557").collect();
        *self = saved;
        for note in found {
            if !self.notes.contains(&note) {
                self.notes.push(note);
            }
        }
    }

    /// 他の繰り返しの中か。
    ///
    /// # 契約
    /// - 後: 他の繰り返しの中なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> bool)]
    fn nested(&self) -> bool {
        self.frames.iter().any(|frame| matches!(frame, Frame::Round { .. } | Frame::Open(..)))
    }

    /// 1回以下の繰り返しの警告。
    ///
    /// # 契約
    /// - 後: 1回以下の繰り返しの警告 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, Place, bool) -> ())]
    fn counted(&mut self, count: u32, head: Place, kept: bool) {
        let hint = if kept { "consider removing [loop]" } else { "forcing loop to unroll" };
        let text = match (self.nested(), count) {
            (false, _) => format!("loop only executes for {count} iteration(s), {hint}"),
            (true, 0) => format!("loop doesn't seem to do anything, {hint}"),
            (true, _) => return,
        };
        self.warn(head, "X3557", text);
    }

    /// 繰り返しの文 `whole`。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 繰り返しの文 `whole` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Statement, Rounds) -> Result<(), Stuck>)]
    pub(super) fn repeat(&mut self, whole: &'a Statement, own: Rounds<'a>) -> Result<(), Stuck> {
        let marks = self.attributed(&whole.attributes, Spot::Loop)?;
        let head = whole.head;
        if let Round::Open(limit) = marks.round {
            return self.forced(own, limit, head);
        }
        let kept = marks.round != Round::Free;
        if !kept && self.once(own, head)? {
            return Ok(());
        }
        let saved = self.clone();
        match self.open(own, Plan { limit: FORCED, cut: false }) {
            Ok(Some(count)) => {
                let few = count <= 1;
                if few && !(marks.round == Round::Quick && count == 1) {
                    self.counted(count, head, marks.round == Round::Kept);
                    if marks.round == Round::Kept && count == 0 {
                        self.warn(head, "X3557", "loop doesn't seem to do anything, consider removing [loop]".to_owned());
                    }
                }
                if (kept && count == 0) || !kept && (few || (!forks(own.body) && self.better(&saved, own, head, count))) {
                    return Ok(());
                }
                self.restore(saved);
            }
            Err(Stuck::Wrong) if self.notes.last().is_some_and(|note| note.text == BEYOND) => {
                let found = self.notes.pop();
                self.restore(saved);
                self.notes.extend(found);
                return Err(self.overrun(own, head, kept));
            }
            Err(stuck @ (Stuck::Array(_) | Stuck::Wrong)) => return Err(stuck),
            Ok(None) | Err(Stuck::Refused(_)) => self.restore(saved),
        }
        let saved = self.clone();
        match self.round(own, head, marks.round == Round::Kept) {
            Err(Stuck::Wrong) if self.notes.last().is_some_and(|note| note.code == "X3512") => {
                *self = saved;
                self.forced(own, None, head)
            }
            Err(Stuck::Wrong) if self.notes.last().is_some_and(|note| note.text == UNWRITTEN) => {
                let place = self.notes.last().and_then(|note| note.place).absent(Absent::Empty, head);
                *self = saved;
                self.warn(place, "X3550", format!("{UNWRITTEN}, forcing loop to unroll"));
                self.within(own, head)
            }
            made => made,
        }
    }

    /// `count` 回開いた今の形が、`saved` から命令の繰り返しにするより良いか。
    ///
    /// # 契約
    /// - 後: `count` 回開いた今の形が、`saved` から命令の繰り返しにするより良いなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Self, Rounds, Place, u32) -> bool)]
    fn better(&self, saved: &Self, own: Rounds<'a>, head: Place, count: u32) -> bool {
        let start = saved.build.steps.len();
        let hard = heavy(self.build.steps.get(start..).absent(Absent::PastEnd, &[]));
        if hard && count > FREE {
            return false;
        }
        let mut tried = saved.clone();
        if tried.round(own, head, false).is_err() {
            return true;
        }
        let steps = tried.build.steps.get(start..).absent(Absent::PastEnd, &[]);
        if reads(steps, |cell| matches!(cell.base, Base::Table(_, _, Some(_)))) {
            return true;
        }
        !hard && !reads(steps, |cell| matches!(cell.base, Base::Constant(_, _, _, Some(_))))
    }

    /// 並びの外を選ぶまで回る繰り返しの誤り。命令の繰り返しにしてみて分かる分も書く。
    ///
    /// # 契約
    /// - 後: 並びの外を選ぶまで回る繰り返しの誤り。命令の繰り返しにしてみて分かる分も書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Rounds, Place, bool) -> Stuck)]
    fn overrun(&mut self, own: Rounds<'a>, head: Place, kept: bool) -> Stuck {
        let mut tried = self.clone();
        let made = tried.round(own, head, kept);
        if let Some(place) = tried.notes.last().filter(|note| made.is_err() && note.text == UNWRITTEN).and_then(|note| note.place) { self.warn(place, "X3550", format!("{UNWRITTEN}, forcing loop to unroll")) } else {
            let place = own.test.or(own.until).map(|test| test.place).absent(Absent::Omitted, own.body.place);
            self.wrong(place, "X3696", "infinite loop detected - loop never exits".to_owned());
        }
        Stuck::Wrong
    }

    /// 並びの外を選ぶ前の回まで開く。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 並びの外を選ぶ前の回まで開く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Rounds, Place) -> Result<(), Stuck>)]
    fn within(&mut self, own: Rounds<'a>, head: Place) -> Result<(), Stuck> {
        for limit in 1..=FREE {
            let mut tried = self.clone();
            match tried.open(own, Plan { limit, cut: true }) {
                Err(Stuck::Wrong) if tried.notes.last().is_some_and(|note| note.text == BEYOND) => {
                    return self.open(own, Plan { limit: limit.saturating_sub(1), cut: true }).map(drop);
                }
                Err(stuck) => return Err(stuck),
                Ok(_) => {}
            }
        }
        self.forced(own, None, head)
    }

    /// 必ず開く。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 必ず開く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Rounds, Option<u32>, Place) -> Result<(), Stuck>)]
    fn forced(&mut self, own: Rounds<'a>, limit: Option<u32>, head: Place) -> Result<(), Stuck> {
        let plan = Plan { limit: limit.absent(Absent::Omitted, FORCED), cut: limit.is_some() };
        if self.open(own, plan)?.is_some() {
            return Ok(());
        }
        let text = "unable to unroll loop, loop does not appear to terminate in a timely manner (1024 iterations)";
        Err(self.wrong(head, "X3511", text.to_owned()))
    }
}
