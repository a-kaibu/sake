//! 分かれ道と、文の並び。

use sake_num::{Absent, OrAbsent as _};
use crate::numbers::{short, small};
use crate::lower::ending::{plain, sloped};
use sake_ordered::BTreeMap;

use crate::tree::{Action, Expr, Node, Statement, Unary};
use crate::lower::attribute::{Marks, Spot};
use crate::lower::code::{Base, Cell, Op, Step};
use crate::lower::layout;
use crate::lower::repeat::Rounds;
use crate::lower::{Lower, Stuck};
mod statements;
mod branching;

/// 変数の番号ごとの、今の値。
pub(super) type Env = BTreeMap<usize, Vec<Cell>>;

/// 今の道がどうなったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Path {
    /// 続く。
    Alive,
    /// 印を立てて、囲む範囲の終わりまで飛ばす。
    Skipped,
    /// もう戻らない。
    Gone,
}

/// 抜け出した所: その時の値と、写しを入れる穴の番号。
pub(super) type Exit = (Env, usize);

/// `break` と `continue` の行き先。
#[derive(Clone, Debug)]
pub(super) enum Frame<'a> {
    /// 命令の繰り返し。
    Round {
        /// `break` した所。
        exits: Vec<Exit>,
        /// 次の回に移った所。
        agains: Vec<Exit>,
        /// 次の回に移る前に計算する式。
        step: Option<&'a Expr>,
        /// 次の回に移る前に調べる条件。
        until: Option<&'a Expr>,
    },
    /// 命令の `switch`。
    Switch(Vec<Exit>),
    /// 開いた繰り返し。`break` と `continue` の印の変数。
    Open(usize, usize),
    /// 開いた `switch`。`break` の印の変数。
    Picked(usize),
}

/// 分かれ道を1つにまとめるかの指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hint {
    /// 書かれていない。
    Free,
    /// `[branch]`
    Branch,
    /// `[flatten]`
    Flatten,
}

/// 印が無くても1つにまとめる、命令の数の上限。
const FLAT: usize = 6;

impl<'a> Lower<'a> {

    /// 文の並び。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 文の並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &[Statement]) -> Result<(), Stuck>)]
    pub(super) fn list(&mut self, all: &'a [Statement]) -> Result<(), Stuck> {
        let Some((first, rest)) = all.split_first() else { return Ok(()) };
        self.statement(first)?;
        self.guarded(&mut |own| own.list(rest))
    }

    /// 印が立っていない時だけ `rest` を続ける。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 印が立っていない時だけ `rest` を続ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self, rest — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &mut F) -> Result<(), Stuck>)]
    pub(super) fn guarded<F: FnMut(&mut Self) -> Result<(), Stuck>>(&mut self, rest: &mut F) -> Result<(), Stuck> {
        if self.path != Path::Alive {
            return Ok(());
        }
        let real = self.frames.iter().rposition(|frame| matches!(frame, Frame::Round { .. } | Frame::Switch(_)));
        let (mut near, mut far) = (vec![Cell::word(0)], vec![Cell::word(0)]);
        for (flag, depth) in self.flags.clone() {
            let cell = self.env.get(&flag).and_then(|cells| cells.first()).copied().absent(Absent::NotFound, Cell::new(Base::Lost));
            let beyond = real.is_some_and(|real| real >= depth);
            let own = if beyond { &mut far } else { &mut near };
            *own = self.build.each(Op::OR, &[own, &[cell]]);
        }
        let far = Cell::at(&far, 0);
        if far.as_word() != Some(0) {
            let mut raised: Vec<usize> = Vec::new();
            for &(flag, depth) in &self.flags {
                let set = self.env.get(&flag).and_then(|cells| cells.first()).is_some_and(|cell| cell.as_word() != Some(0));
                if set && real.is_some_and(|real| real >= depth) {
                    raised.push(flag);
                }
            }
            self.fork(far, true, Hint::Branch, &mut |own| {
                if let &[only] = raised.as_slice() {
                    own.env.insert(only, vec![Cell::word(u32::MAX)]);
                }
                own.escape()
            }, &mut |own| {
                own.lowered(real);
                Ok(())
            })?;
        }
        let near = Cell::at(&near, 0);
        if self.path != Path::Alive {
            return Ok(());
        }
        if near.as_word() == Some(0) {
            return rest(self);
        }
        self.fork(near, false, Hint::Free, &mut |own| {
            own.lowered(None);
            rest(own)
        }, &mut |_| Ok(()))
    }

    /// 印を下ろす。`real` があれば、その番号の範囲より外へ抜ける印だけ。
    ///
    /// # 契約
    /// - 後: 印を下ろす。`real` があれば、その番号の範囲より外へ抜ける印だけ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Option<usize>) -> ())]
    fn lowered(&mut self, real: Option<usize>) {
        for (flag, depth) in &self.flags {
            if real.is_none_or(|real| real >= *depth) {
                self.env.insert(*flag, vec![Cell::word(0)]);
            }
        }
    }

    /// 一番内側の命令の繰り返しか `switch` を抜ける。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 一番内側の命令の繰り返しか `switch` を抜ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stuck>)]
    pub(super) fn escape(&mut self) -> Result<(), Stuck> {
        let hole = self.hole();
        let env = self.env.clone();
        for frame in self.frames.iter_mut().rev() {
            if let Frame::Round { exits, .. } | Frame::Switch(exits) = frame {
                exits.push((env, hole));
                self.build.steps.push(Step::Break);
                self.path = Path::Gone;
                return Ok(());
            }
        }
        Err(Stuck::Wrong)
    }

    /// 後で写しを入れる穴。
    ///
    /// # 契約
    /// - 後: 後で写しを入れる穴 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> usize)]
    pub(super) fn hole(&mut self) -> usize {
        let hole = self.holes.len();
        self.holes.push(Vec::new());
        self.build.steps.push(Step::Hole(hole));
        hole
    }
}
