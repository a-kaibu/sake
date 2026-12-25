//! 分かれ道と、文の並び。

use crate::numbers::{short, small};
use crate::lower::ending::{plain, sloped};
use std::collections::BTreeMap;

use crate::tree::{Action, Expr, Node, Statement, Unary};
use crate::lower::attribute::{Marks, Spot};
use crate::lower::code::{Base, Cell, Op, Step};
use crate::lower::layout;
use crate::lower::repeat::Rounds;
use crate::lower::{Lower, Stuck};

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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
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
    /// - 変える: self, rest
    /// - 失敗: 変えうる self, rest — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    // Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
    #[flux_rs::trusted]
    #[flux_rs::spec(fn(&mut Self, &mut F) -> Result<(), Stuck>)]
    pub(super) fn guarded<F: FnMut(&mut Self) -> Result<(), Stuck>>(&mut self, rest: &mut F) -> Result<(), Stuck> {
        if self.path != Path::Alive {
            return Ok(());
        }
        let real = self.frames.iter().rposition(|frame| matches!(frame, Frame::Round { .. } | Frame::Switch(_)));
        let (mut near, mut far) = (vec![Cell::word(0)], vec![Cell::word(0)]);
        for (flag, depth) in self.flags.clone() {
            let cell = self.env.get(&flag).and_then(|cells| cells.first()).copied().unwrap_or(Cell::word(0));
            let beyond = real.is_some_and(|real| real >= depth);
            let own = if beyond { &mut far } else { &mut near };
            *own = self.build.each(Op::OR, &[own, &[cell]]);
        }
        let far = far.first().copied().unwrap_or(Cell::word(0));
        if far.as_word() != Some(0) {
            let raised: Vec<usize> = self
                .flags
                .iter()
                .filter(|(flag, depth)| {
                    let set = self.env.get(flag).and_then(|cells| cells.first()).is_some_and(|cell| cell.as_word() != Some(0));
                    set && real.is_some_and(|real| real >= *depth)
                })
                .map(|own| own.0)
                .collect();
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
        let near = near.first().copied().unwrap_or(Cell::word(0));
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self) -> usize)]
    pub(super) fn hole(&mut self) -> usize {
        let hole = self.holes.len();
        self.holes.push(Vec::new());
        self.build.steps.push(Step::Hole(hole));
        hole
    }

    /// 分かれ道。`test` が 0 でない (`nonzero` でなければ 0 の) 時に `then`、他は `other`。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 分かれ道。`test` が 0 でない (`nonzero` でなければ 0 の) 時に `then`、他は `other` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Cell, bool, Hint, &mut A, &mut B) -> Result<(), Stuck>)]
    pub(super) fn fork<A: FnMut(&mut Self) -> Result<(), Stuck>, B: FnMut(&mut Self) -> Result<(), Stuck>>(
        &mut self,
        test: Cell,
        nonzero: bool,
        hint: Hint,
        then: &mut A,
        other: &mut B,
    ) -> Result<(), Stuck> {
        if let Some(value) = test.as_word() {
            return if (value != 0) == nonzero { then(self) } else { other(self) };
        }
        let before = self.env.clone();
        let outer = self.build.nested();
        then(self)?;
        let mut taken = self.build.close(outer);
        let (first, one) = (core::mem::replace(&mut self.env, before), core::mem::replace(&mut self.path, Path::Alive));
        let outer = self.build.nested();
        other(self)?;
        let mut left = self.build.close(outer);
        let (second, two) = (core::mem::take(&mut self.env), self.path);
        let size = plain(&taken).zip(plain(&left)).map(|(own, rest)| own.saturating_add(rest));
        let slope = sloped(&taken) || sloped(&left);
        let flat = one != Path::Gone
            && two != Path::Gone
            && size.is_some_and(|size| match hint {
                Hint::Free => size <= FLAT || slope,
                Hint::Branch => false,
                Hint::Flatten => true,
            });
        self.path = match (one, two) {
            (Path::Alive, _) | (_, Path::Alive) => Path::Alive,
            (Path::Skipped, _) | (_, Path::Skipped) => Path::Skipped,
            (Path::Gone, Path::Gone) => Path::Gone,
        };
        if flat {
            self.inlined(taken, test, nonzero);
            self.inlined(left, test, !nonzero);
            let (own, rest) = if nonzero { (first, second) } else { (second, first) };
            self.env = self.merged(test, &own, &rest);
            return Ok(());
        }
        self.env = match (one, two) {
            (Path::Gone, _) => second,
            (_, Path::Gone) => first,
            (Path::Alive | Path::Skipped, Path::Alive | Path::Skipped) => {
                let holes = [self.holes.len(), self.holes.len().saturating_add(1)];
                self.holes.extend([Vec::new(), Vec::new()]);
                let [yes, no] = holes;
                taken.push(Step::Hole(yes));
                left.push(Step::Hole(no));
                self.met(&[(first, yes), (second, no)])
            }
        };
        self.build.steps.push(Step::If { test, nonzero, then: taken, other: left });
        Ok(())
    }

    /// まとめた枝の命令を積む。
    ///
    /// # 契約
    /// - 後: まとめた枝の命令を積む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Vec<Step>, Cell, bool) -> ())]
    fn inlined(&mut self, steps: Vec<Step>, test: Cell, nonzero: bool) {
        for step in steps {
            match step {
                Step::Discard(cell, own) => {
                    let gate = self.truth(test, nonzero);
                    let cell = self.truth(cell, own);
                    let both = self.build.each(Op::AND, &[&[gate], &[cell]]);
                    self.build.steps.push(Step::Discard(both.first().copied().unwrap_or(gate), true));
                }
                step @ (Step::Do(_) | Step::Copy(_) | Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Return) => self.build.steps.push(step),
            }
        }
    }

    /// 0 か全部 1 のどちらかにした条件。
    ///
    /// # 契約
    /// - 後: 0 か全部 1 のどちらかにした条件 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Cell, bool) -> Cell)]
    fn truth(&mut self, cell: Cell, nonzero: bool) -> Cell {
        let own = self.logic(&[cell]);
        let own = if nonzero { own } else { self.build.each(Op::NOT, &[&own]) };
        own.first().copied().unwrap_or(cell)
    }

    /// `movc` で合わせた値。
    ///
    /// # 契約
    /// - 後: `movc` で合わせた値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Cell, &Env, &Env) -> Env)]
    fn merged(&mut self, test: Cell, own: &Env, rest: &Env) -> Env {
        let mut made = Env::new();
        for (&number, left) in own {
            let Some(right) = rest.get(&number) else { continue };
            let mut cells = left.clone();
            for row in self.rows(number, left.len()) {
                let differ: Vec<usize> = row.into_iter().filter(|&at| left.get(at) != right.get(at)).collect();
                let pick = |all: &[Cell]| -> Vec<Cell> { differ.iter().filter_map(|&at| all.get(at)).copied().collect() };
                let (yes, no) = (pick(left), pick(right));
                let (yes, no): (Vec<Cell>, Vec<Cell>) = yes
                    .into_iter()
                    .zip(no)
                    .map(|(yes, no)| match (yes.base, no.base) {
                        (Base::Unset(_), _) => (no, no),
                        (_, Base::Unset(_)) => (yes, yes),
                        (_, _) => (yes, no),
                    })
                    .unzip();
                let outer = core::mem::replace(&mut self.build.exact, self.precise.variable(number));
                let joined = if differ.is_empty() { Vec::new() } else { self.build.each(Op::MOVC, &[&[test], &yes, &no]) };
                self.build.exact = outer;
                for (at, cell) in differ.into_iter().zip(joined) {
                    if let Some(slot) = cells.get_mut(at) {
                        *slot = cell;
                    }
                }
            }
            made.insert(number, cells);
        }
        made
    }

    /// 変数 `number` の `width` 個の成分を、レジスタに置く単位で分けたもの。
    ///
    /// # 契約
    /// - 後: 変数 `number` の `width` 個の成分を、レジスタに置く単位で分けたもの @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    // Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
    #[flux_rs::trusted]
    #[flux_rs::spec(fn(&Self, usize, usize) -> Vec<Vec<usize>>)]
    pub(super) fn rows(&self, number: usize, width: usize) -> Vec<Vec<usize>> {
        let map = match self.program.variables.get(number) {
            Some(own) => layout::spread(&own.kind, 0).0,
            None => (0..width).map(|at| (short(at >> 2), 0)).collect(),
        };
        let all: Vec<(usize, u32)> = map.iter().enumerate().take(width).map(|(at, &(row, _))| (at, row)).collect();
        all.chunk_by(|left, right| left.1 == right.1).map(|part| part.iter().map(|own| own.0).collect()).collect()
    }

    /// いくつもの道 `exits` の合わさる所の値。違う値は、それぞれの穴で新しい値に写す。
    ///
    /// # 契約
    /// - 後: いくつもの道 `exits` の合わさる所の値。違う値は、それぞれの穴で新しい値に写す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Exit]) -> Env)]
    pub(super) fn met(&mut self, exits: &[Exit]) -> Env {
        let Some(((first, _), _)) = exits.split_first() else { return Env::new() };
        let mut made = Env::new();
        for (&number, own) in first {
            if !exits.iter().all(|(env, _)| env.contains_key(&number)) {
                continue;
            }
            let mut cells = own.clone();
            for row in self.rows(number, own.len()) {
                let at_exit = |env: &Env, at: usize| env.get(&number).and_then(|cells| cells.get(at)).copied().unwrap_or(Cell::new(Base::Unset(0)));
                let differ: Vec<usize> =
                    row.into_iter().filter(|&at| exits.iter().any(|(env, _)| own.get(at).is_some_and(|&own| !own.same(at_exit(env, at))))).collect();
                if differ.is_empty() {
                    continue;
                }
                let mask = differ.iter().all(|&at| exits.iter().all(|(env, _)| self.build.masked(at_exit(env, at))));
                let value = self.build.value(differ.len(), mask);
                for (lane, &at) in differ.iter().enumerate() {
                    let lane = small(lane);
                    for (env, hole) in exits {
                        let cell = at_exit(env, at);
                        if !cell.vacant() && let Some(copies) = self.holes.get_mut(*hole) {
                            copies.push(((value, lane), cell));
                        }
                    }
                    if let Some(slot) = cells.get_mut(at) {
                        *slot = Cell::new(Base::Lane(value, lane));
                    }
                }
            }
            made.insert(number, cells);
        }
        made
    }

    /// 文1つ。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 文の命令と、書き換えた値が今の道に加わる。もう抜けた道の文は何も加えない @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Statement) -> Result<(), Stuck>)]
    fn statement(&mut self, own: &'a Statement) -> Result<(), Stuck> {
        self.current = own.place;
        let bare = matches!(own.action, Action::Empty | Action::Declare(_));
        let spot = match own.action {
            Action::If(..) => Spot::If,
            Action::Switch(..) => Spot::Switch,
            Action::Empty | Action::Express(_) | Action::Declare(_) | Action::Block(_) | Action::For(..) | Action::While(..) | Action::Do(..) | Action::Return(_) | Action::Break | Action::Continue | Action::Discard => Spot::Other,
        };
        let round = matches!(own.action, Action::For(..) | Action::While(..) | Action::Do(..));
        let marks = if bare || round { Marks::default() } else { self.attributed(&own.attributes, spot)? };
        match &own.action {
            Action::Empty => Ok(()),
            Action::Express(expr) => {
                let count = self.notes.len();
                self.eval(expr)?;
                if matches!(expr.node, crate::tree::Node::Binary(..)) {
                    let mut at = 0_usize;
                    self.notes.retain(|note| {
                        at = at.saturating_add(1);
                        at <= count || !matches!(note.code, "X4008" | "X4010")
                    });
                }
                Ok(())
            }
            Action::Declare(all) => {
                for &number in all {
                    self.declare(number)?;
                }
                Ok(())
            }
            Action::Block(all) => self.list(all),
            Action::If(test, then, other) => {
                let hint = if marks.branch {
                    Hint::Branch
                } else if marks.flatten {
                    Hint::Flatten
                } else {
                    Hint::Free
                };
                self.current = own.head;
                let (cell, nonzero) = self.condition(test)?;
                let other = other.as_deref();
                self.fork(cell, nonzero, hint, &mut |own| own.statement(then), &mut |own| other.map_or(Ok(()), |other| own.statement(other)))
            }
            Action::For(first, test, step, body) => {
                self.statement(first)?;
                self.repeat(own, Rounds { test: test.as_ref(), until: None, step: step.as_ref(), body })
            }
            Action::While(test, body) => self.repeat(own, Rounds { test: Some(test), until: None, step: None, body }),
            Action::Do(body, test) => self.repeat(own, Rounds { test: None, until: Some(test), step: None, body }),
            Action::Switch(choice, groups) => {
                self.current = own.head;
                self.choose(choice, groups)
            }
            Action::Return(value) => self.give(value.as_ref()),
            Action::Break => self.quit(own),
            Action::Continue => self.again(own),
            Action::Discard => {
                self.build.steps.push(Step::Discard(Cell::word(u32::MAX), true));
                Ok(())
            }
        }
    }

    /// 条件の値と、0 でない時に入るか。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 条件の値と、0 でない時に入るか @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr) -> Result<(Cell, bool), Stuck>)]
    pub(super) fn condition(&mut self, test: &Expr) -> Result<(Cell, bool), Stuck> {
        let place = test.place;
        let (test, nonzero) = match &test.node {
            Node::Unary(Unary::Not, own) => (&**own, false),
            Node::Literal(_) | Node::Loose(_) | Node::Text | Node::Null | Node::Variable(_) | Node::Member(..) | Node::Index(..) | Node::Mips(_) | Node::Level(..) | Node::Pick(..) | Node::Unary(..) | Node::Step { .. } | Node::Binary(..) | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Convert(_) | Node::Build(_) | Node::Call(..) | Node::Send(..) | Node::Intrinsic(..) | Node::Method(..) => (test, true),
        };
        let exact = self.precise.test(place);
        Ok((self.exactly(exact, &mut |own| own.read(test))?.first().copied().unwrap_or(Cell::word(0)), nonzero))
    }

    /// 関数の中の変数の宣言。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 関数の中の変数の宣言 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<(), Stuck>)]
    fn declare(&mut self, number: usize) -> Result<(), Stuck> {
        use crate::usage::Word;
        let own = self.variable(number)?;
        let (kind, initial, fixed, place) = (own.kind.clone(), own.initial.clone(), own.usage.has(Word::Static), own.place);
        if fixed {
            return Ok(());
        }
        self.current = place;
        if initial.is_some() && !self.arrays.contains_key(&number) {
            let cells = self.unset(Some(number), &kind);
            self.env.insert(number, cells);
        }
        let exact = self.precise.variable(number);
        let cells = match self.exactly(exact, &mut |own| own.started(&kind, initial.as_deref()))? {
            Some(cells) => cells,
            None => self.unset(Some(number), &kind),
        };
        self.place(number, cells)
    }

    /// 変数 `number` に、新しい値 `cells` を置く。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 変数 `number` に、新しい値 `cells` を置く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, usize, Vec<Cell>) -> Result<(), Stuck>)]
    pub(super) fn place(&mut self, number: usize, cells: Vec<Cell>) -> Result<(), Stuck> {
        if self.arrays.contains_key(&number) {
            let spot = self.home(number)?;
            return self.store(&spot, &cells);
        }
        self.env.insert(number, cells);
        Ok(())
    }

    /// `break`
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 今の値を持って、一番内側の繰り返しか `switch` の出口へ続く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Statement) -> Result<(), Stuck>)]
    fn quit(&mut self, own: &Statement) -> Result<(), Stuck> {
        match self.frames.last() {
            Some(Frame::Round { .. } | Frame::Switch(_)) => self.escape(),
            Some(&(Frame::Open(flag, _) | Frame::Picked(flag))) => {
                self.raise(flag);
                Ok(())
            }
            None => Err(self.wrong(own.place, "X3518", "break must be inside loop".to_owned())),
        }
    }

    /// 印を立てる。
    ///
    /// # 契約
    /// - 後: 印を立てる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, usize) -> ())]
    pub(super) fn raise(&mut self, flag: usize) {
        self.env.insert(flag, vec![Cell::word(u32::MAX)]);
        self.path = Path::Skipped;
    }

    /// `continue`
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 今の値を持って、一番内側の繰り返しの次の一周へ続く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Statement) -> Result<(), Stuck>)]
    fn again(&mut self, own: &Statement) -> Result<(), Stuck> {
        let at = self.frames.iter().rposition(|frame| matches!(frame, Frame::Round { .. } | Frame::Open(..)));
        let Some(at) = at else { return Err(self.wrong(own.place, "X3519", "continue must be inside loop".to_owned())) };
        let inner = self.frames.iter().skip(at).any(|frame| matches!(frame, Frame::Switch(_) | Frame::Picked(_)));
        if inner {
            return Err(self.wrong(own.place, "X3708", "continue cannot be used in a switch".to_owned()));
        }
        if let Some(&Frame::Open(_, flag)) = self.frames.get(at) {
            self.raise(flag);
            return Ok(());
        }
        self.advance(at, true)
    }

    /// 命令の繰り返しか `switch` を抜けた後、どの道でも立った印があれば飛ばし続ける。
    ///
    /// # 契約
    /// - 後: 命令の繰り返しか `switch` を抜けた後、どの道でも立った印があれば飛ばし続ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self) -> ())]
    pub(super) fn resumed(&mut self) {
        if self.path == Path::Alive {
            self.path = Path::Skipped;
        }
        self.woken();
    }

    /// 印の範囲を抜けた後、まだ飛ばす印があれば飛ばし続ける。
    ///
    /// # 契約
    /// - 後: 印の範囲を抜けた後、まだ飛ばす印があれば飛ばし続ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self) -> ())]
    pub(super) fn woken(&mut self) {
        if self.path == Path::Skipped {
            let still = self.flags.iter().any(|(flag, _)| self.env.get(flag).is_some_and(|cells| cells.first() == Some(&Cell::word(u32::MAX))));
            self.path = if still { Path::Skipped } else { Path::Alive };
        }
    }
}
