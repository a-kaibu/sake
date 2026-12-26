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
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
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
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self) -> bool)]
    fn nested(&self) -> bool {
        self.frames.iter().any(|frame| matches!(frame, Frame::Round { .. } | Frame::Open(..)))
    }

    /// 1回以下の繰り返しの警告。
    ///
    /// # 契約
    /// - 後: 1回以下の繰り返しの警告 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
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
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Rounds, Option<u32>, Place) -> Result<(), Stuck>)]
    fn forced(&mut self, own: Rounds<'a>, limit: Option<u32>, head: Place) -> Result<(), Stuck> {
        let plan = Plan { limit: limit.absent(Absent::Omitted, FORCED), cut: limit.is_some() };
        if self.open(own, plan)?.is_some() {
            return Ok(());
        }
        let text = "unable to unroll loop, loop does not appear to terminate in a timely manner (1024 iterations)";
        Err(self.wrong(head, "X3511", text.to_owned()))
    }

    /// 初めの回で必ず抜ける繰り返しなら、`if` にする。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 初めの回で必ず抜ける繰り返しなら、`if` にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Rounds, Place) -> Result<bool, Stuck>)]
    fn once(&mut self, own: Rounds<'a>, head: Place) -> Result<bool, Stuck> {
        let saved = self.clone();
        let (cell, nonzero) = match own.test {
            Some(test) => {
                self.current = head;
                self.condition(test)?
            }
            None => (Cell::word(1), true),
        };
        if cell.as_word().is_some_and(|value| (value != 0) != nonzero) {
            self.restore(saved);
            return Ok(false);
        }
        let (broke, again) = self.opened();
        let mut left = false;
        let made = self.fork(cell, nonzero, Hint::Free, &mut |lower| {
            lower.statement_in(own.body)?;
            left = lower.path != Path::Alive && lower.env.get(&again).and_then(|cells| cells.first()) == Some(&Cell::word(0));
            Ok(())
        }, &mut |_| Ok(()));
        if !matches!(made, Err(Stuck::Array(_))) && (!left || made.is_err()) {
            self.restore(saved);
            return Ok(false);
        }
        made?;
        self.flags.truncate(self.flags.len().saturating_sub(2));
        self.frames.pop();
        self.env.remove(&broke);
        self.env.remove(&again);
        self.woken();
        self.counted(u32::from(own.until.is_some()), head, false);
        Ok(true)
    }

    /// 繰り返しを開く。答えは終わりまで進んだ回数で、決まらなければ無い。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`。答えは終わりまで進んだ回数で、決まらなければ `Ok(None)`
    /// - 後: 繰り返しを開く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Rounds, Plan) -> Result<Option<u32>, Stuck>)]
    fn open(&mut self, own: Rounds<'a>, plan: Plan) -> Result<Option<u32>, Stuck> {
        let (broke, again) = (self.flag(), self.flag());
        self.frames.push(Frame::Open(broke, again));
        let depth = self.frames.len();
        self.flags.push((broke, depth));
        let done = self.turn(own, [broke, again], plan, true)?;
        self.flags.pop();
        self.frames.pop();
        self.env.remove(&broke);
        self.env.remove(&again);
        self.woken();
        Ok(done)
    }

    /// 開いた繰り返しの1回と、その後の回。`marks` は抜けた印と、次の回へ飛ばす印。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 開いた繰り返しの1回と、その後の回。`marks` は抜けた印と、次の回へ飛ばす印 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Rounds, [usize; 2], Plan, bool) -> Result<Option<u32>, Stuck>)]
    fn turn(&mut self, own: Rounds<'a>, marks: [usize; 2], plan: Plan, first: bool) -> Result<Option<u32>, Stuck> {
        let [broke, again] = marks;
        if plan.limit == 0 && plan.cut {
            return Ok(Some(0));
        }
        if let Some(test) = if first { own.test } else { own.test.or(own.until) } {
            let (cell, nonzero) = self.condition(test)?;
            if let Some(value) = cell.as_word() {
                if (value != 0) != nonzero {
                    return Ok(Some(0));
                }
            } else if plan.cut {
                self.fork(cell, nonzero, Hint::Free, &mut |_| Ok(()), &mut |lower| {
                    lower.raise(broke);
                    Ok(())
                })?;
            } else {
                return Ok(None);
            }
        }
        let Some(left) = plan.limit.checked_sub(1) else { return Ok(None) };
        let mut done = Some(0);
        self.guarded(&mut |lower| {
            lower.flags.push((again, lower.frames.len()));
            lower.statement_in(own.body)?;
            lower.flags.pop();
            lower.env.insert(again, vec![Cell::word(0)]);
            lower.woken();
            lower.guarded(&mut |lower| {
                if let Some(step) = own.step {
                    lower.eval(step)?;
                }
                done = lower.turn(own, marks, Plan { limit: left, ..plan }, false)?.map(|count| count.saturating_add(1));
                Ok(())
            })
        })?;
        Ok(done)
    }

    /// 命令の繰り返し。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 命令の繰り返し @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Rounds, Place, bool) -> Result<(), Stuck>)]
    fn round(&mut self, own: Rounds<'a>, head: Place, kept: bool) -> Result<(), Stuck> {
        let mut all: BTreeSet<(usize, usize)> = BTreeSet::new();
        for (&number, cells) in &self.env {
            for (at, cell) in cells.iter().enumerate() {
                if !matches!(cell.base, Base::Thing(..)) {
                    all.insert((number, at));
                }
            }
        }
        if holds(own.body) {
            let saved = self.clone();
            self.opened();
            let made = self.statement_in(own.body);
            self.restore(saved);
            if let Err(stuck @ Stuck::Array(_)) = made {
                return Err(stuck);
            }
        }
        let mut wanted = all;
        loop {
            let saved = self.clone();
            let made = self.attempt(own, &wanted)?;
            if made.changed.len() != wanted.len() {
                *self = saved;
                wanted = made.changed;
                continue;
            }
            if made.idle {
                let hint = if kept { "consider removing [loop]" } else { "forcing loop to unroll" };
                if !kept {
                    self.restore(saved);
                }
                self.warn(head, "X3557", format!("loop doesn't seem to do anything, {hint}"));
                if kept {
                    self.warn(head, "X3551", "infinite loop detected - loop writes no values".to_owned());
                }
            } else if let Some(place) = made.steep {
                self.restore(saved);
                let text = "gradient instruction used in a loop with varying iteration, attempting to unroll the loop";
                self.warn(place, "X3570", text.to_owned());
                return self.forced(own, None, head);
            }
            return Ok(());
        }
    }

    /// 印で抜ける本体の範囲を開く。答えは、`break` の印と `continue` の印。
    ///
    /// # 契約
    /// - 後: 一番内側の範囲が、二つの新しい印を持つ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self) -> (usize, usize))]
    fn opened(&mut self) -> (usize, usize) {
        let (broke, again) = (self.flag(), self.flag());
        self.frames.push(Frame::Open(broke, again));
        let depth = self.frames.len();
        self.flags.extend([(broke, depth), (again, depth)]);
        (broke, again)
    }

    /// 成分 `wanted` が回ごとに変わるとみなした繰り返し。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 成分 `wanted` が回ごとに変わるとみなした繰り返し @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Rounds, &BTreeSet<(usize, usize)>) -> Result<Attempt, Stuck>)]
    fn attempt(&mut self, own: Rounds<'a>, wanted: &BTreeSet<(usize, usize)>) -> Result<Attempt, Stuck> {
        let heads = self.heads(wanted);
        let slopes = self.slopes.len();
        let outer = self.build.nested();
        self.frames.push(Frame::Round { exits: Vec::new(), agains: Vec::new(), step: own.step, until: own.until });
        let at = self.frames.len().saturating_sub(1);
        if let Some(test) = own.test {
            self.departed(at, test)?;
        }
        let start = self.build.steps.len();
        self.statement_in(own.body)?;
        let calm = self.path == Path::Alive && pure(self.build.steps.get(start..).absent(Absent::PastEnd, &[]));
        if self.path == Path::Alive {
            self.guarded(&mut |_| Ok(()))?;
        }
        if self.path == Path::Alive {
            self.advance(at, false)?;
        }
        let Some(Frame::Round { exits: ends, agains, .. }) = self.frames.pop() else { return Err(Stuck::Wrong) };
        let steps = self.build.close(outer);
        let changed = self.linked(&heads, &agains);
        let idle = calm && changed.is_empty();
        let mut tests = Vec::new();
        exits(&steps, &mut tests);
        let steep = self.slopes.get(slopes).copied().filter(|_| tests.iter().any(|&cell| self.varies(cell, false)));
        self.build.steps.push(Step::Loop(steps));
        if ends.is_empty() && !idle {
            if !returns(own.body) {
                let place = own.test.or(own.until).map(|test| test.place).absent(Absent::Omitted, own.body.place);
                return Err(self.wrong(place, "X3696", "infinite loop detected - loop never exits".to_owned()));
            }
            self.path = Path::Alive;
        } else if !idle {
            self.path = Path::Alive;
            self.env = self.met(&ends);
            self.resumed();
        }
        Ok(Attempt { changed, idle, steep })
    }

    /// 値 `cell` が、隣の画素と違い得るか。`deep` なら、物から読んだ値は読む所が違う時だけ違う。
    ///
    /// # 契約
    /// - 後: 値 `cell` が、隣の画素と違い得るか。`deep` なら、物から読んだ値は読む所が違う時だけ違う @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Cell, bool) -> bool)]
    pub(super) fn varies(&self, cell: Cell, deep: bool) -> bool {
        let mut waiting = vec![cell];
        let mut seen = BTreeSet::new();
        while let Some(cell) = waiting.pop() {
            match cell.base {
                Base::Input(register, _) if !self.flats.contains(&register) => return true,
                Base::Lane(value, lane) if seen.insert((value, lane)) => {
                    match self.build.fetched(value) {
                        Some(own) if deep => waiting.extend(own),
                        Some(_) => return true,
                        None => {}
                    }
                    waiting.extend(self.build.origin(Cell::new(cell.base)).into_iter().flat_map(|own| own.1));
                    waiting.extend(self.copied.get(&(value, lane)).into_iter().flatten());
                }
                Base::Special(_) => return true,
                Base::Word(_) | Base::Lane(..) | Base::Input(..) | Base::Constant(..) | Base::Table(..) | Base::Thing(..) | Base::Unset(_) | Base::Lost => {}
            }
        }
        false
    }

    /// 回ごとに変わる成分の値を作り、初めの値を写す。
    ///
    /// # 契約
    /// - 後: 回ごとに変わる成分の値を作り、初めの値を写す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &BTreeSet<(usize, usize)>) -> Heads)]
    fn heads(&mut self, wanted: &BTreeSet<(usize, usize)>) -> Heads {
        let mut heads = Heads::new();
        let mut copies = Copies::new();
        let sizes: Vec<(usize, usize)> = self.env.iter().map(|(&number, cells)| (number, cells.len())).collect();
        for (number, width) in sizes {
            for row in self.rows(number, width) {
                let own: Vec<usize> = row.into_iter().filter(|&at| wanted.contains(&(number, at))).collect();
                if own.is_empty() {
                    continue;
                }
                let mask = number >= self.program.variables.len();
                let value = self.build.value(own.len(), mask);
                for (lane, at) in own.into_iter().enumerate() {
                    let lane = small(lane);
                    if let Some(slot) = self.env.get_mut(&number).and_then(|cells| cells.get_mut(at)) {
                        let first = core::mem::replace(slot, Cell::new(Base::Lane(value, lane)));
                        self.copied.entry((value, lane)).or_default().push(first);
                        if !first.vacant() {
                            copies.push(((value, lane), first));
                        }
                    }
                    heads.push(((number, at), (value, lane)));
                }
            }
        }
        self.build.steps.push(Step::Copy(copies));
        heads
    }

    /// 次の回への写しを穴に入れる。答えは、変わった成分。
    ///
    /// # 契約
    /// - 後: 次の回への写しを穴に入れる。答えは、変わった成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Heads, &[Exit]) -> BTreeSet<(usize, usize)>)]
    fn linked(&mut self, heads: &Heads, agains: &[Exit]) -> BTreeSet<(usize, usize)> {
        let mut changed = BTreeSet::new();
        for &((number, at), (value, lane)) in heads {
            let head = Cell::new(Base::Lane(value, lane));
            for (env, hole) in agains {
                let cell = env.get(&number).and_then(|cells| cells.get(at)).copied().absent(Absent::NotFound, Cell::new(Base::Lost));
                if cell == head {
                    continue;
                }
                changed.insert((number, at));
                self.copied.entry((value, lane)).or_default().push(cell);
                if !cell.vacant() && let Some(copies) = self.holes.get_mut(*hole) {
                    copies.push(((value, lane), cell));
                }
            }
        }
        changed
    }

    /// 条件が成り立たなければ `at` 番目の範囲を抜ける。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 条件が成り立たなければ `at` 番目の範囲を抜ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, usize, &Expr) -> Result<(), Stuck>)]
    fn departed(&mut self, at: usize, test: &Expr) -> Result<(), Stuck> {
        let flipped = match &test.node {
            Node::Binary(operator, left, right) => opposite(*operator).map(|operator| (operator, left, right)),
            Node::Literal(_) | Node::Loose(_) | Node::Text | Node::Null | Node::Variable(_) | Node::Member(..) | Node::Index(..) | Node::Mips(_) | Node::Level(..) | Node::Pick(..) | Node::Unary(..) | Node::Step { .. } | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Convert(_) | Node::Build(_) | Node::Call(..) | Node::Send(..) | Node::Intrinsic(..) | Node::Method(..) => None,
        };
        let (cell, nonzero) = if let Some((operator, left, right)) = flipped {
            let exact = self.precise.test(test.place);
            let made = self.exactly(exact, &mut |lower| {
                let (own, other) = (lower.eval(left)?, lower.eval(right)?);
                Ok(lower.binary(operator, sort_of(&left.kind), &own, &other))
            })?;
            (Cell::at(&made, 0), true)
        } else {
            let (cell, nonzero) = self.condition(test)?;
            (cell, !nonzero)
        };
        if cell.as_word().is_some_and(|value| (value != 0) != nonzero) {
            return Ok(());
        }
        let hole = self.hole();
        let env = self.env.clone();
        self.build.steps.push(Step::BreakIf(cell, nonzero));
        if let Some(Frame::Round { exits, .. }) = self.frames.get_mut(at) {
            exits.push((env, hole));
        }
        Ok(())
    }

    /// `at` 番目の繰り返しの、次の回に移る。`jump` なら `continue` を積む。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: `at` 番目の繰り返しの、次の回に移る。`jump` なら `continue` を積む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, usize, bool) -> Result<(), Stuck>)]
    pub(super) fn advance(&mut self, at: usize, jump: bool) -> Result<(), Stuck> {
        let Some(&Frame::Round { step, until, .. }) = self.frames.get(at) else { return Err(Stuck::Wrong) };
        if let Some(step) = step {
            self.eval(step)?;
        }
        if let Some(until) = until {
            self.departed(at, until)?;
        }
        let hole = self.hole();
        let env = self.env.clone();
        if let Some(Frame::Round { agains, .. }) = self.frames.get_mut(at) {
            agains.push((env, hole));
        }
        if jump {
            self.build.steps.push(Step::Continue);
        }
        self.path = Path::Gone;
        Ok(())
    }

    /// 繰り返しの中身。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 繰り返しの中身 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Statement) -> Result<(), Stuck>)]
    fn statement_in(&mut self, body: &'a Statement) -> Result<(), Stuck> {
        self.list(core::slice::from_ref(body))
    }
}
