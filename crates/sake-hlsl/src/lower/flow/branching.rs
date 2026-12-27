//! 分岐と合流。
use super::*;

impl Lower<'_> {
    /// 分かれ道。`test` が 0 でない (`nonzero` でなければ 0 の) 時に `then`、他は `other`。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 分かれ道。`test` が 0 でない (`nonzero` でなければ 0 の) 時に `then`、他は `other` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Cell, bool, Hint, &mut A, &mut B) -> Result<(), Stuck>)]
    pub(in crate::lower) fn fork<A: FnMut(&mut Self) -> Result<(), Stuck>, B: FnMut(&mut Self) -> Result<(), Stuck>>(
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
    #[flux_rs::spec(fn(&mut Self, Vec<Step>, Cell, bool) -> ())]
    pub(super) fn inlined(&mut self, steps: Vec<Step>, test: Cell, nonzero: bool) {
        for step in steps {
            match step {
                Step::Discard(cell, own) => {
                    let gate = self.truth(test, nonzero);
                    let cell = self.truth(cell, own);
                    let both = self.build.each(Op::AND, &[&[gate], &[cell]]);
                    self.build.steps.push(Step::Discard(Cell::at(&both, 0), true));
                }
                step @ (Step::Do(_) | Step::Copy(_) | Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Return) => self.build.steps.push(step),
            }
        }
    }

    /// 0 か全部 1 のどちらかにした条件。
    ///
    /// # 契約
    /// - 後: 0 か全部 1 のどちらかにした条件 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Cell, bool) -> Cell)]
    pub(super) fn truth(&mut self, cell: Cell, nonzero: bool) -> Cell {
        let own = self.logic(&[cell]);
        let own = if nonzero { own } else { self.build.each(Op::NOT, &[&own]) };
        Cell::at(&own, 0)
    }

    /// `movc` で合わせた値。
    ///
    /// # 契約
    /// - 後: `movc` で合わせた値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Cell, &Env, &Env) -> Env)]
    pub(super) fn merged(&mut self, test: Cell, own: &Env, rest: &Env) -> Env {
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
    #[flux_rs::spec(fn(&Self, usize, usize) -> Vec<Vec<usize>>)]
    pub(in crate::lower) fn rows(&self, number: usize, width: usize) -> Vec<Vec<usize>> {
        let map = match self.program.variables.get(number) {
            Some(own) => layout::spread(&own.kind, 0).0,
            None => (0..width).map(|at| (short(at >> 2), 0)).collect(),
        };
        let mut made: Vec<Vec<usize>> = Vec::new();
        let mut before = None;
        for (at, (row, _)) in map.into_iter().enumerate().take(width) {
            match made.last_mut() {
                Some(part) if before == Some(row) => part.push(at),
                Some(_) | None => made.push(vec![at]),
            }
            before = Some(row);
        }
        made
    }

    /// いくつもの道 `exits` の合わさる所の値。違う値は、それぞれの穴で新しい値に写す。
    ///
    /// # 契約
    /// - 後: いくつもの道 `exits` の合わさる所の値。違う値は、それぞれの穴で新しい値に写す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Exit]) -> Env)]
    pub(in crate::lower) fn met(&mut self, exits: &[Exit]) -> Env {
        let Some(((first, _), _)) = exits.split_first() else { return Env::new() };
        let mut made = Env::new();
        for (&number, own) in first {
            if !exits.iter().all(|(env, _)| env.contains_key(&number)) {
                continue;
            }
            let mut cells = own.clone();
            for row in self.rows(number, own.len()) {
                let at_exit = |env: &Env, at: usize| env.get(&number).and_then(|cells| cells.get(at)).copied().absent(Absent::NotFound, Cell::new(Base::Lost));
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
}
