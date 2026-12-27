//! 文ごとの下ろし方。
use super::*;

impl<'a> Lower<'a> {
    /// 文1つ。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 文の命令と、書き換えた値が今の道に加わる。もう抜けた道の文は何も加えない @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Statement) -> Result<(), Stuck>)]
    pub(super) fn statement(&mut self, own: &'a Statement) -> Result<(), Stuck> {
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
                self.fork(cell, nonzero, hint, &mut |own| own.statement(then), &mut |own| other.map(|other| own.statement(other)).absent(Absent::Omitted, Ok(())))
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Expr) -> Result<(Cell, bool), Stuck>)]
    pub(in crate::lower) fn condition(&mut self, test: &Expr) -> Result<(Cell, bool), Stuck> {
        let place = test.place;
        let (test, nonzero) = match &test.node {
            Node::Unary(Unary::Not, own) => (&**own, false),
            Node::Literal(_) | Node::Loose(_) | Node::Text | Node::Null | Node::Variable(_) | Node::Member(..) | Node::Index(..) | Node::Mips(_) | Node::Level(..) | Node::Pick(..) | Node::Unary(..) | Node::Step { .. } | Node::Binary(..) | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Convert(_) | Node::Build(_) | Node::Call(..) | Node::Send(..) | Node::Intrinsic(..) | Node::Method(..) => (test, true),
        };
        let exact = self.precise.test(place);
        Ok((Cell::at(&self.exactly(exact, &mut |own| own.read(test))?, 0), nonzero))
    }

    /// 関数の中の変数の宣言。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 関数の中の変数の宣言 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<(), Stuck>)]
    pub(super) fn declare(&mut self, number: usize) -> Result<(), Stuck> {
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
        let started = self.exactly(exact, &mut |own| own.started(&kind, initial.as_deref()))?;
        let cells = started.absent_with(Absent::Omitted, || self.unset(Some(number), &kind));
        self.place(number, cells)
    }

    /// 変数 `number` に、新しい値 `cells` を置く。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 変数 `number` に、新しい値 `cells` を置く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, usize, Vec<Cell>) -> Result<(), Stuck>)]
    pub(in crate::lower) fn place(&mut self, number: usize, cells: Vec<Cell>) -> Result<(), Stuck> {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Statement) -> Result<(), Stuck>)]
    pub(super) fn quit(&mut self, own: &Statement) -> Result<(), Stuck> {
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
    #[flux_rs::spec(fn(&mut Self, usize) -> ())]
    pub(in crate::lower) fn raise(&mut self, flag: usize) {
        self.env.insert(flag, vec![Cell::word(u32::MAX)]);
        self.path = Path::Skipped;
    }

    /// `continue`
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 今の値を持って、一番内側の繰り返しの次の一周へ続く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Statement) -> Result<(), Stuck>)]
    pub(super) fn again(&mut self, own: &Statement) -> Result<(), Stuck> {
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
    #[flux_rs::spec(fn(&mut Self) -> ())]
    pub(in crate::lower) fn resumed(&mut self) {
        if self.path == Path::Alive {
            self.path = Path::Skipped;
        }
        self.woken();
    }

    /// 印の範囲を抜けた後、まだ飛ばす印があれば飛ばし続ける。
    ///
    /// # 契約
    /// - 後: 印の範囲を抜けた後、まだ飛ばす印があれば飛ばし続ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> ())]
    pub(in crate::lower) fn woken(&mut self) {
        if self.path == Path::Skipped {
            let still = self.flags.iter().any(|(flag, _)| self.env.get(flag).is_some_and(|cells| cells.first() == Some(&Cell::word(u32::MAX))));
            self.path = if still { Path::Skipped } else { Path::Alive };
        }
    }
}
