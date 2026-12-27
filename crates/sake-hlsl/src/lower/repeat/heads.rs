//! 繰り返しの頭の値と抜け方をたどる。
use super::*;

impl<'a> Lower<'a> {
    /// 値 `cell` が、隣の画素と違い得るか。`deep` なら、物から読んだ値は読む所が違う時だけ違う。
    ///
    /// # 契約
    /// - 後: 値 `cell` が、隣の画素と違い得るか。`deep` なら、物から読んだ値は読む所が違う時だけ違う @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Cell, bool) -> bool)]
    pub(in crate::lower) fn varies(&self, cell: Cell, deep: bool) -> bool {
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
    #[flux_rs::spec(fn(&mut Self, &BTreeSet<(usize, usize)>) -> Heads)]
    pub(super) fn heads(&mut self, wanted: &BTreeSet<(usize, usize)>) -> Heads {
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
    #[flux_rs::spec(fn(&mut Self, &Heads, &[Exit]) -> BTreeSet<(usize, usize)>)]
    pub(super) fn linked(&mut self, heads: &Heads, agains: &[Exit]) -> BTreeSet<(usize, usize)> {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, usize, &Expr) -> Result<(), Stuck>)]
    pub(super) fn departed(&mut self, at: usize, test: &Expr) -> Result<(), Stuck> {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, usize, bool) -> Result<(), Stuck>)]
    pub(in crate::lower) fn advance(&mut self, at: usize, jump: bool) -> Result<(), Stuck> {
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Statement) -> Result<(), Stuck>)]
    pub(super) fn statement_in(&mut self, body: &'a Statement) -> Result<(), Stuck> {
        self.list(core::slice::from_ref(body))
    }
}
