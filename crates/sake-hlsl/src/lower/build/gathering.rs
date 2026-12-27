//! 値の組み立てと寄せ集め。
use super::*;
mod pairs;
pub(in crate::lower) use pairs::whole;
use pairs::{scattered, mixed, grouped};

impl Builder {
    /// 他の命令にまとめ直さない、成分ごとの演算。
    ///
    /// # 契約
    /// - 後: 他の命令にまとめ直さない、成分ごとの演算 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Op, &[&[Cell]]) -> Vec<Cell>)]
    pub(in crate::lower) fn direct(&mut self, op: Op, arguments: &[&[Cell]]) -> Vec<Cell> {
        let width = arguments.iter().map(|all| all.len()).max().absent(Absent::Empty, 0);
        let mut waiting: Vec<(Op, Vec<Cell>)> = Vec::new();
        let mut answers: Vec<Result<Cell, usize>> = Vec::new();
        for lane in 0..width {
            let mut own: Vec<Cell> =
                arguments.iter().map(|all| Cell::spread(all, lane)).collect();
            let mut op = op;
            let done = loop {
                let same = own.first() == own.get(1);
                if self.saturate || (!same && op != Op::MOVC && own.iter().any(|cell| cell.vacant())) {
                    break None;
                }
                let masked = own.first().is_some_and(|&cell| self.masked(cell));
                match ease(op, &own, masked, self.exact && op.rounds()) {
                    Eased::Done(cell) => break Some(cell),
                    Eased::Turn(other, cells) => (op, own) = (other, cells),
                    Eased::Kept => match self.deeper(op, &own) {
                        Some(turned) => (op, own) = turned,
                        None => break None,
                    },
                }
            };
            if op.swaps() && own.first().is_some_and(|first| first.as_word().is_some()) && own.get(1).is_some_and(|second| second.as_word().is_none()) {
                own.swap(0, 1);
            }
            answers.push(match done {
                Some(cell) => Ok(cell),
                None => Err(waiting.iter().position(|one| one.0 == op && one.1 == own).absent_with(Absent::NotFound, || {
                    waiting.push((op, own));
                    waiting.len().saturating_sub(1)
                })),
            });
        }
        let mut ready: Vec<Option<Cell>> = vec![None; waiting.len()];
        while let Some(op) = waiting.iter().zip(&ready).find(|(_, cell)| cell.is_none()).map(|((op, _), _)| *op) {
            let picked: Vec<usize> = (0..waiting.len())
                .filter(|&at| ready.get(at) == Some(&None) && waiting.get(at).is_some_and(|one| one.0 == op))
                .take(4)
                .collect();
            let amount = |at: usize| waiting.get(at).and_then(|one| one.1.get(1));
            let picked: Vec<usize> = match picked.first() {
                Some(&first) if op.shifts() && !self.modern => picked.iter().copied().filter(|&at| amount(at) == amount(first)).collect(),
                _ => picked,
            };
            let lanes: Vec<Vec<Cell>> = picked.iter().filter_map(|&at| waiting.get(at)).map(|one| one.1.clone()).collect();
            let cells = self.packed(op, &lanes);
            for (at, cell) in picked.into_iter().zip(cells) {
                if let Some(slot) = ready.get_mut(at) {
                    *slot = Some(cell);
                }
            }
        }
        answers.into_iter().map(|one| match one {
                Ok(cell) => cell,
                Err(at) => ready.get(at).copied().flatten().absent(Absent::NotFound, Cell::new(Base::Lost)),
            }).collect()
    }

    /// 4 個までの成分の演算を、1つの値にする。`lanes` は成分ごとの引数。
    ///
    /// # 契約
    /// - 後: 4 個までの成分の演算を、1つの値にする。`lanes` は成分ごとの引数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Op, &[Vec<Cell>]) -> Vec<Cell>)]
    pub(super) fn packed(&mut self, op: Op, lanes: &[Vec<Cell>]) -> Vec<Cell> {
        let key = (op, self.saturate, self.exact, lanes.to_vec());
        if let Some(found) = self.find(&key) {
            return found;
        }
        let groups = grouped(lanes);
        let count = lanes.first().map(Vec::len).absent(Absent::Empty, 0);
        let columns: Vec<Vec<Cell>> = (0..count).map(|at| lanes.iter().filter_map(|all| all.get(at)).copied().collect()).collect();
        let costs: usize = columns.iter().map(|all| scattered(all)).fold(1, usize::saturating_add);
        let mask = self.yields(op, lanes);
        let (groups, lanes) = if groups.len() > 1 && costs <= groups.len().saturating_add(1) && op != Op::MOV {
            let columns: Vec<Vec<Cell>> = columns.into_iter().map(|all| self.gathered(&all)).collect();
            let lanes: Vec<Vec<Cell>> =
                (0..lanes.len()).map(|lane| columns.iter().filter_map(|all| all.get(lane)).copied().collect()).collect();
            (vec![(0..lanes.len()).collect()], lanes)
        } else {
            (groups, lanes.to_vec())
        };
        let value = self.value(lanes.len(), mask);
        for group in groups {
            let own: Vec<&Vec<Cell>> = group.iter().filter_map(|&at| lanes.get(at)).collect();
            let sources = (0..count).map(|at| own.iter().filter_map(|all| all.get(at)).copied().collect()).collect();
            let lanes = group.iter().enumerate().map(|(at, &lane)| (small(lane), small(at))).collect();
            self.done(op, value, lanes, sources);
        }
        let cells = Self::lanes(value, lanes.len());
        if self.saturate {
            self.limits.insert(value);
        } else {
            self.origins.extend(cells.iter().filter_map(|cell| cell.lane()).zip(lanes.into_iter().map(|own| (op, own))));
        }
        self.remember(key, cells.clone());
        cells
    }

    /// 値 `value` の成分 `lanes` に書く命令を積む。
    ///
    /// # 契約
    /// - 後: 今の並びの最後が、`sources` を引数に持つ命令 `op` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Op, usize, Vec<(u8, u8)>, Vec<Vec<Cell>>) -> ())]
    pub(super) fn done(&mut self, op: Op, value: usize, lanes: Vec<(u8, u8)>, sources: Vec<Vec<Cell>>) {
        let out = Out { target: Target::Value(value), lanes };
        self.steps.push(Step::Do(Inst { op, precise: self.exact, saturate: self.saturate, outs: [Some(out), None], sources, fetch: None, array: None }));
    }

    /// 成分 `cell` を作った命令と引数。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 成分 `cell` を作った命令と引数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Cell) -> Option<(Op, Vec<Cell>)>)]
    pub(in crate::lower) fn origin(&self, cell: Cell) -> Option<(Op, Vec<Cell>)> {
        cell.lane().filter(|_| cell.bare()).and_then(|lane| self.origins.get(&lane)).cloned()
    }

    /// 引数を作った命令まで見て、別の命令にできれば、その形。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 引数を作った命令まで見て、別の命令にできれば、その形 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Op, &[Cell]) -> Option<(Op, Vec<Cell>)>)]
    pub(super) fn deeper(&self, op: Op, own: &[Cell]) -> Option<(Op, Vec<Cell>)> {
        let &[left, right] = own else { return None };
        if op != Op::MUL || self.exact {
            return None;
        }
        [(left, right), (right, left)].into_iter().find_map(|(own, other)| {
            let (from, parts) = self.origin(own)?;
            match *parts.as_slice() {
                [test, yes, no] if from == Op::MOVC && yes.as_real() == Some(1.0) && no.as_word() == Some(0) => {
                    Some((Op::MOVC, vec![test, other, no]))
                }
                _ => None,
            }
        })
    }

    /// 1つのレジスタから読めるようにする。
    ///
    /// # 契約
    /// - 後: 1つのレジスタから読めるようにする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> Vec<Cell>)]
    pub(in crate::lower) fn gathered(&mut self, cells: &[Cell]) -> Vec<Cell> {
        if mixed(cells) == 0 {
            return cells.to_vec();
        }
        let mut distinct: Vec<Cell> = Vec::new();
        for &cell in cells {
            if !distinct.contains(&cell) {
                distinct.push(cell);
            }
        }
        let saturate = core::mem::take(&mut self.saturate);
        let lanes: Vec<Vec<Cell>> = distinct.iter().map(|&cell| vec![cell]).collect();
        let made = self.packed(Op::MOV, &lanes);
        self.saturate = saturate;
        cells
            .iter()
            .map(|cell| distinct.iter().position(|own| own == cell).and_then(|at| made.get(at)).copied().absent(Absent::NotFound, Cell::new(Base::Lost)))
            .collect()
    }

    /// 物を読む命令。
    ///
    /// # 契約
    /// - 後: 物を読む命令 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Op, usize, &[&[Cell]], Fetch) -> Vec<Cell>)]
    pub(in crate::lower) fn fetch(&mut self, op: Op, width: usize, arguments: &[&[Cell]], fetch: Fetch) -> Vec<Cell> {
        let sources: Vec<Vec<Cell>> = arguments.iter().map(|all| self.gathered(all)).collect();
        let value = self.value(width, false);
        self.fetched.insert(value, sources.concat());
        let out = Out { target: Target::Value(value), lanes: whole(width) };
        self.steps.push(Step::Do(Inst { op, precise: self.exact, saturate: false, outs: [Some(out), None], sources, fetch: Some(fetch), array: None }));
        Self::lanes(value, width)
    }

    /// 値 `value` が、物から読んだ値なら、読むのに使った成分。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 値 `value` が、物から読んだ値なら、読むのに使った成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, usize) -> Option<&[Cell]>)]
    pub(in crate::lower) fn fetched(&self, value: usize) -> Option<&[Cell]> {
        self.fetched.get(&value).map(Vec::as_slice)
    }

    /// 値 `value` が、0 から 1 に収めた値か。
    ///
    /// # 契約
    /// - 後: 値 `value` が、0 から 1 に収めた値なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, usize) -> bool)]
    pub(in crate::lower) fn limited(&self, value: usize) -> bool {
        self.limits.contains(&value)
    }

    /// 足す番号にする: 値の成分。
    ///
    /// # 契約
    /// - 後: 足す番号にする: 値の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Cell) -> (usize, u8))]
    pub(in crate::lower) fn index(&mut self, cell: Cell) -> (usize, u8) {
        if cell.bare()
            && let Some(found) = cell.lane()
        {
            return found;
        }
        self.packed(Op::MOV, &[vec![cell]]).first().and_then(|cell| cell.lane()).absent(Absent::Empty, crate::lower::allocate::NOWHERE)
    }

    /// 書かれた表に `rows` を置き、最初のレジスタを返す。
    ///
    /// # 契約
    /// - 後: 書かれた表に `rows` を置き、最初のレジスタを返す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[[u32; 4]]) -> u32)]
    pub(in crate::lower) fn tabled(&mut self, rows: &[[u32; 4]]) -> u32 {
        let found = (0..self.table.len()).find(|&at| self.table.get(at..).is_some_and(|rest| rest.starts_with(rows)));
        let at = found.absent_with(Absent::Omitted, || {
            let at = self.table.len();
            self.table.extend_from_slice(rows);
            at
        });
        short(at)
    }
}
