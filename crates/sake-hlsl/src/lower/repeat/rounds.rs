//! 繰り返しを一周ずつ展開する。
use super::*;

impl<'a> Lower<'a> {
    /// 初めの回で必ず抜ける繰り返しなら、`if` にする。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 初めの回で必ず抜ける繰り返しなら、`if` にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Rounds, Place) -> Result<bool, Stuck>)]
    pub(super) fn once(&mut self, own: Rounds<'a>, head: Place) -> Result<bool, Stuck> {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Rounds, Plan) -> Result<Option<u32>, Stuck>)]
    pub(super) fn open(&mut self, own: Rounds<'a>, plan: Plan) -> Result<Option<u32>, Stuck> {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Rounds, [usize; 2], Plan, bool) -> Result<Option<u32>, Stuck>)]
    pub(super) fn turn(&mut self, own: Rounds<'a>, marks: [usize; 2], plan: Plan, first: bool) -> Result<Option<u32>, Stuck> {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Rounds, Place, bool) -> Result<(), Stuck>)]
    pub(super) fn round(&mut self, own: Rounds<'a>, head: Place, kept: bool) -> Result<(), Stuck> {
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
    #[flux_rs::spec(fn(&mut Self) -> (usize, usize))]
    pub(super) fn opened(&mut self) -> (usize, usize) {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Rounds, &BTreeSet<(usize, usize)>) -> Result<Attempt, Stuck>)]
    pub(super) fn attempt(&mut self, own: Rounds<'a>, wanted: &BTreeSet<(usize, usize)>) -> Result<Attempt, Stuck> {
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
}
