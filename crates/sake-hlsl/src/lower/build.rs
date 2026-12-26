//! 命令を順に積む。

use sake_num::{Absent, OrAbsent as _};
use crate::numbers::{short, small};
use sake_ordered::{BTreeMap, BTreeSet};

use crate::lower::code::{Base, Cell, Fetch, Inst, Op, Out, Step, Target};
use crate::lower::constant::{Eased, ease};

/// 同じ計算を見つけるための鍵。
type Key = (Op, bool, bool, Vec<Vec<Cell>>);

/// 積んでいる途中の命令。
#[derive(Clone, Debug)]
pub(super) struct Builder {
    /// ずらす量を成分ごとに変えられるか。4 の対象ではできない。
    modern: bool,
    /// 今の並び。
    pub(super) steps: Vec<Step>,
    /// 値ごとの成分の数。
    pub(super) widths: Vec<u8>,
    /// 値ごとの、0 か全部 1 のどちらかだけを持つか。
    masks: Vec<bool>,
    /// もう計算した値。入れ子の範囲ごと。
    known: Vec<BTreeMap<Key, Vec<Cell>>>,
    /// 書かれた表。
    pub(super) table: Vec<[u32; 4]>,
    /// 次に積む命令の答えを 0 から 1 に収める。
    saturate: bool,
    /// 書かれたとおりに計算する。積と和を1つにせず、同じ値の計算にもまとめ直さない。
    pub(super) exact: bool,
    /// 成分を作った命令と引数。
    origins: BTreeMap<(usize, u8), (Op, Vec<Cell>)>,
    /// 物から読んだ値。
    fetched: BTreeMap<usize, Vec<Cell>>,
    /// 0 から 1 に収めた値。
    limits: BTreeSet<usize>,
    /// 値の累乗の成分の、元の値と数。
    pub(super) powers: BTreeMap<(usize, u8), (Cell, u32)>,
}

impl Builder {
    /// 空の並び。`modern` は 5 以上の対象。
    ///
    /// # 契約
    /// - 後: 空の並び。`modern` は 5 以上の対象 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(bool) -> Self)]
    pub(super) fn new(modern: bool) -> Self {
        Self { modern, steps: Vec::new(), widths: Vec::new(), masks: Vec::new(), known: vec![BTreeMap::new()], table: Vec::new(), saturate: false, exact: false, origins: BTreeMap::new(), fetched: BTreeMap::new(), limits: BTreeSet::new(), powers: BTreeMap::new() }
    }

    /// 5 以上の対象か。
    ///
    /// # 契約
    /// - 後: 5 以上の対象なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn is_modern(&self) -> bool {
        self.modern
    }

    /// 成分が `width` 個の新しい値。
    ///
    /// # 契約
    /// - 後: 成分が `width` 個の新しい値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, usize, bool) -> usize)]
    pub(super) fn value(&mut self, width: usize, mask: bool) -> usize {
        let number = self.widths.len();
        self.widths.push(small(width));
        self.masks.push(mask);
        number
    }

    /// 値 `value` の全部の成分。
    ///
    /// # 契約
    /// - 後: 値 `value` の全部の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(usize, usize) -> Vec<Cell>)]
    pub(super) fn lanes(value: usize, width: usize) -> Vec<Cell> {
        (0..width).map(|lane| Cell::new(Base::Lane(value, small(lane)))).collect()
    }

    /// 0 か全部 1 のどちらかか。
    ///
    /// # 契約
    /// - 後: 0 か全部 1 のどちらかなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Cell) -> bool)]
    pub(super) fn masked(&self, cell: Cell) -> bool {
        match cell.base {
            Base::Word(value) => value == 0 || value == u32::MAX,
            Base::Lane(value, _) => cell.bare() && self.masks.get(value).copied().absent(Absent::PastEnd, false),
            Base::Unset(_) => true,
            Base::Input(..) | Base::Constant(..) | Base::Table(..) | Base::Special(_) | Base::Thing(..) | Base::Lost => false,
        }
    }

    /// 入れ子の範囲で `body` を積み、積まれた命令と答えを返す。
    ///
    /// # 契約
    /// - 後: 入れ子の範囲で `body` を積み、積まれた命令と答えを返す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self) -> Vec<Step>)]
    pub(super) fn nested(&mut self) -> Vec<Step> {
        self.known.push(BTreeMap::new());
        core::mem::take(&mut self.steps)
    }

    /// 入れ子の範囲を閉じて、中の命令を返す。
    ///
    /// # 契約
    /// - 後: 入れ子の範囲を閉じて、中の命令を返す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Vec<Step>) -> Vec<Step>)]
    pub(super) fn close(&mut self, outer: Vec<Step>) -> Vec<Step> {
        self.known.pop();
        core::mem::replace(&mut self.steps, outer)
    }

    /// もう計算した値。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: もう計算した値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, &Key) -> Option<Vec<Cell>>)]
    fn find(&self, key: &Key) -> Option<Vec<Cell>> {
        let turned = key.0.swaps().then(|| {
            let lanes = key.3.iter().map(|own| {
                let mut own = own.clone();
                if own.len() > 1 {
                    own.swap(0, 1);
                }
                own
            });
            (key.0, key.1, key.2, lanes.collect())
        });
        let exact = (!key.2).then(|| (key.0, key.1, true, key.3.clone()));
        self.known.iter().rev().find_map(|scope| scope.get(key).or_else(|| scope.get(turned.as_ref()?)).or_else(|| scope.get(exact.as_ref()?)).cloned())
    }

    /// 計算した値を覚える。
    ///
    /// # 契約
    /// - 後: 計算した値を覚える @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Key, Vec<Cell>) -> ())]
    fn remember(&mut self, key: Key, cells: Vec<Cell>) {
        if let Some(scope) = self.known.last_mut() {
            scope.insert(key, cells);
        }
    }

    /// 命令 `op` の答えが 0 か全部 1 のどちらかだけになるか。
    ///
    /// # 契約
    /// - 後: 命令 `op` の答えが 0 か全部 1 のどちらかだけになるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Op, &[Vec<Cell>]) -> bool)]
    fn yields(&self, op: Op, lanes: &[Vec<Cell>]) -> bool {
        match op {
            Op::LT | Op::GE | Op::EQ | Op::NE | Op::ILT | Op::IGE | Op::IEQ | Op::INE | Op::ULT | Op::UGE => true,
            Op::AND | Op::OR | Op::XOR | Op::NOT => lanes.iter().flatten().all(|&cell| self.masked(cell)),
            Op::MOVC => lanes.iter().all(|all| all.iter().skip(1).all(|&cell| self.masked(cell))),
            _ => false,
        }
    }

    /// 0 から 1 に収める `op`。
    ///
    /// # 契約
    /// - 後: 0 から 1 に収める `op` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, &[&[Cell]]) -> Vec<Cell>)]
    pub(super) fn clamped(&mut self, op: Op, arguments: &[&[Cell]]) -> Vec<Cell> {
        if let (Op::MOV, &[own]) = (op, arguments)
            && own.iter().all(|&cell| self.unit(cell))
        {
            return own.to_vec();
        }
        let (op, arguments) = match arguments {
            [own, one] if op == Op::MUL && one.iter().all(|cell| cell.as_real() == Some(1.0)) => (Op::MOV, core::slice::from_ref(own)),
            _ => (op, arguments),
        };
        if let (Op::MOV, &[own]) = (op, arguments)
            && let Some(own) = own.iter().map(|cell| cell.as_real()).collect::<Option<Vec<f32>>>()
        {
            return own.into_iter().map(|value| Cell::real(if value > 0.0 { value.min(1.0) } else { 0.0 })).collect();
        }
        self.saturate = true;
        let made = self.each(op, arguments);
        self.saturate = false;
        made
    }

    /// 成分ごとの演算。引数の長さが 1 なら、全部の成分で同じ値を読む。
    ///
    /// # 契約
    /// - 後: 成分ごとの演算。引数の長さが 1 なら、全部の成分で同じ値を読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, &[&[Cell]]) -> Vec<Cell>)]
    pub(super) fn each(&mut self, op: Op, arguments: &[&[Cell]]) -> Vec<Cell> {
        if self.exact && let (Op::MAD, &[left, right, last]) = (op, arguments) {
            let part = self.each(Op::MUL, &[left, right]);
            return self.each(Op::ADD, &[&part, last]);
        }
        let kept = self.saturate || self.exact && op.rounds() && op != Op::DIV;
        if !kept && let Some(made) = self.reformed(op, arguments) {
            return made;
        }
        self.direct(op, arguments)
    }

    /// 書かれた `mad`。
    ///
    /// # 契約
    /// - 後: 書かれた `mad` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, [&[Cell]; 3]) -> Vec<Cell>)]
    pub(super) fn mad(&mut self, arguments: [&[Cell]; 3]) -> Vec<Cell> {
        if self.exact { self.direct(Op::MAD, &arguments) } else { self.each(Op::MAD, &arguments) }
    }

    /// 他の命令にまとめ直さない、成分ごとの演算。
    ///
    /// # 契約
    /// - 後: 他の命令にまとめ直さない、成分ごとの演算 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, &[&[Cell]]) -> Vec<Cell>)]
    pub(super) fn direct(&mut self, op: Op, arguments: &[&[Cell]]) -> Vec<Cell> {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, &[Vec<Cell>]) -> Vec<Cell>)]
    fn packed(&mut self, op: Op, lanes: &[Vec<Cell>]) -> Vec<Cell> {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, usize, Vec<(u8, u8)>, Vec<Vec<Cell>>) -> ())]
    fn done(&mut self, op: Op, value: usize, lanes: Vec<(u8, u8)>, sources: Vec<Vec<Cell>>) {
        let out = Out { target: Target::Value(value), lanes };
        self.steps.push(Step::Do(Inst { op, precise: self.exact, saturate: self.saturate, outs: [Some(out), None], sources, fetch: None, array: None }));
    }

    /// 成分 `cell` を作った命令と引数。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 成分 `cell` を作った命令と引数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Cell) -> Option<(Op, Vec<Cell>)>)]
    pub(super) fn origin(&self, cell: Cell) -> Option<(Op, Vec<Cell>)> {
        cell.lane().filter(|_| cell.bare()).and_then(|lane| self.origins.get(&lane)).cloned()
    }

    /// 引数を作った命令まで見て、別の命令にできれば、その形。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 引数を作った命令まで見て、別の命令にできれば、その形 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Op, &[Cell]) -> Option<(Op, Vec<Cell>)>)]
    fn deeper(&self, op: Op, own: &[Cell]) -> Option<(Op, Vec<Cell>)> {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> Vec<Cell>)]
    pub(super) fn gathered(&mut self, cells: &[Cell]) -> Vec<Cell> {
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

    /// 符号や絶対値の付かない、同じビットの成分にする。
    ///
    /// # 契約
    /// - 後: 符号や絶対値の付かない、同じビットの成分にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> Vec<Cell>)]
    pub(super) fn bits(&mut self, cells: &[Cell]) -> Vec<Cell> {
        if cells.iter().all(|cell| cell.bare()) { cells.to_vec() } else { {
            let lanes: Vec<Vec<Cell>> = cells.iter().map(|&cell| vec![cell]).collect();
            lanes.chunks(4).flat_map(|part| self.packed(Op::MOV, part)).collect()
        } }
    }

    /// 成分ごとではない命令。答えは `width` 個の成分の値。
    ///
    /// # 契約
    /// - 後: 成分ごとではない命令。答えは `width` 個の成分の値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, usize, &[&[Cell]]) -> Vec<Cell>)]
    pub(super) fn joined(&mut self, op: Op, width: usize, arguments: &[&[Cell]]) -> Vec<Cell> {
        let sources: Vec<Vec<Cell>> = arguments.iter().map(|all| self.gathered(all)).collect();
        let key = (op, self.saturate, self.exact, sources.clone());
        if let Some(found) = self.find(&key) {
            return found;
        }
        let value = self.value(width, false);
        self.done(op, value, whole(width), sources);
        let cells = Self::lanes(value, width);
        for lane in 0..small(width) {
            self.origins.insert((value, lane), (op, key.3.concat()));
        }
        self.remember(key, cells.clone());
        cells
    }

    /// 書き先が2つの、成分ごとの命令。
    ///
    /// # 契約
    /// - 後: 書き先が2つの、成分ごとの命令 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, &[&[Cell]]) -> [Vec<Cell>; 2])]
    pub(super) fn pair(&mut self, op: Op, arguments: &[&[Cell]]) -> [Vec<Cell>; 2] {
        let width = arguments.iter().map(|all| all.len()).max().absent(Absent::Empty, 0);
        let mut answers = [Vec::new(), Vec::new()];
        if let Some(made) = crate::lower::constant::pair(op, arguments, width) {
            return made;
        }
        for from in (0..width).step_by(4) {
            let count = width.saturating_sub(from).min(4);
            let sources: Vec<Vec<Cell>> = arguments
                .iter()
                .map(|all| {
                    let own: Vec<Cell> =
                        (from..from.saturating_add(count)).map(|at| Cell::spread(all, at)).collect();
                    self.gathered(&own)
                })
                .collect();
            let key = (op, false, self.exact, sources.clone());
            let cells = self.find(&key).absent_with(Absent::NotFound, || {
                let (first, second) = (self.value(count, false), self.value(count, false));
                let outs = [first, second].map(|value| Some(Out { target: Target::Value(value), lanes: whole(count) }));
                self.steps.push(Step::Do(Inst { op, precise: self.exact, saturate: false, outs, sources, fetch: None, array: None }));
                let cells: Vec<Cell> = Self::lanes(first, count).into_iter().chain(Self::lanes(second, count)).collect();
                self.remember(key, cells.clone());
                cells
            });
            let [first, second] = &mut answers;
            first.extend(cells.iter().take(count));
            second.extend(cells.iter().skip(count));
        }
        answers
    }

    /// 物を読む命令。
    ///
    /// # 契約
    /// - 後: 物を読む命令 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, usize, &[&[Cell]], Fetch) -> Vec<Cell>)]
    pub(super) fn fetch(&mut self, op: Op, width: usize, arguments: &[&[Cell]], fetch: Fetch) -> Vec<Cell> {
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
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, usize) -> Option<&[Cell]>)]
    pub(super) fn fetched(&self, value: usize) -> Option<&[Cell]> {
        self.fetched.get(&value).map(Vec::as_slice)
    }

    /// 値 `value` が、0 から 1 に収めた値か。
    ///
    /// # 契約
    /// - 後: 値 `value` が、0 から 1 に収めた値なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, usize) -> bool)]
    pub(super) fn limited(&self, value: usize) -> bool {
        self.limits.contains(&value)
    }

    /// 足す番号にする: 値の成分。
    ///
    /// # 契約
    /// - 後: 足す番号にする: 値の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Cell) -> (usize, u8))]
    pub(super) fn index(&mut self, cell: Cell) -> (usize, u8) {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[[u32; 4]]) -> u32)]
    pub(super) fn tabled(&mut self, rows: &[[u32; 4]]) -> u32 {
        let found = (0..self.table.len()).find(|&at| self.table.get(at..).is_some_and(|rest| rest.starts_with(rows)));
        let at = found.absent_with(Absent::Omitted, || {
            let at = self.table.len();
            self.table.extend_from_slice(rows);
            at
        });
        short(at)
    }
}

/// 成分がそのまま並ぶ写し方。
///
/// # 契約
/// - 後: 成分がそのまま並ぶ写し方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(usize) -> Vec<(u8, u8)>)]
pub(super) fn whole(width: usize) -> Vec<(u8, u8)> {
    (0..width).map(|lane| (small(lane), small(lane))).collect()
}

/// 1つのレジスタから読めない時に、集めるのに要る命令の数。読めれば 0。
///
/// # 契約
/// - 後: 1つのレジスタから読めない時に、集めるのに要る命令の数。読めれば 0 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Cell]) -> usize)]
fn scattered(cells: &[Cell]) -> usize {
    let mut firsts: Vec<Cell> = Vec::new();
    for &cell in cells.iter().filter(|cell| cell.lane().is_none() || !cell.bare()) {
        if !firsts.iter().any(|own| own.mates(cell)) {
            firsts.push(cell);
        }
    }
    if mixed(cells) == 0 { 0 } else { firsts.len() }
}

/// 1度に読めない成分の組の数。1度に読めれば 0。
///
/// # 契約
/// - 後: 1度に読めない成分の組の数。1度に読めれば 0 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Cell]) -> usize)]
fn mixed(cells: &[Cell]) -> usize {
    let mut firsts: Vec<Cell> = Vec::new();
    for &cell in cells {
        if !firsts.iter().any(|own| own.mates(cell)) {
            firsts.push(cell);
        }
    }
    if firsts.len() > 1 { firsts.len() } else { 0 }
}

/// 全部の引数が1つのレジスタから読める成分どうしの組。
///
/// # 契約
/// - 後: 全部の引数が1つのレジスタから読める成分どうしの組 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Vec<Cell>]) -> Vec<Vec<usize>>)]
fn grouped(lanes: &[Vec<Cell>]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (at, own) in lanes.iter().enumerate() {
        let mate = groups.iter_mut().find(|group| {
            group.first().and_then(|&first| lanes.get(first)).is_some_and(|first| first.iter().zip(own).all(|(left, right)| left.mates(*right)))
        });
        match mate {
            Some(group) => group.push(at),
            None => groups.push(vec![at]),
        }
    }
    groups
}
