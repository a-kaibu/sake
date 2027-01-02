//! 命令を順に積む。

use crate::lower::flush::marked;
use sake_num::{Absent, OrAbsent as _};
use crate::numbers::{short, small};
use sake_ordered::{BTreeMap, BTreeSet};

use crate::lower::code::{Base, Cell, Fetch, Inst, Op, Out, Step, Target};
use crate::lower::constant::{Eased, ease};
mod gathering;
pub(super) use gathering::{whole};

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
    #[flux_rs::spec(fn(bool) -> Self)]
    pub(super) fn new(modern: bool) -> Self {
        Self { modern, steps: Vec::new(), widths: Vec::new(), masks: Vec::new(), known: vec![BTreeMap::new()], table: Vec::new(), saturate: false, exact: false, origins: BTreeMap::new(), fetched: BTreeMap::new(), limits: BTreeSet::new(), powers: BTreeMap::new() }
    }

    /// 5 以上の対象か。
    ///
    /// # 契約
    /// - 後: 5 以上の対象なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn is_modern(&self) -> bool {
        self.modern
    }

    /// 成分が `width` 個の新しい値。
    ///
    /// # 契約
    /// - 後: 成分が `width` 個の新しい値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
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
    #[flux_rs::spec(fn(usize, usize) -> Vec<Cell>)]
    pub(super) fn lanes(value: usize, width: usize) -> Vec<Cell> {
        (0..width).map(|lane| Cell::new(Base::Lane(value, small(lane)))).collect()
    }

    /// 0 か全部 1 のどちらかか。
    ///
    /// # 契約
    /// - 後: 0 か全部 1 のどちらかなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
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
    #[flux_rs::spec(fn(&mut Self) -> Vec<Step>)]
    pub(super) fn nested(&mut self) -> Vec<Step> {
        self.known.push(BTreeMap::new());
        core::mem::take(&mut self.steps)
    }

    /// 入れ子の範囲を閉じて、中の命令を返す。
    ///
    /// # 契約
    /// - 後: 入れ子の範囲を閉じて、中の命令を返す @test(sake::guests d3dcompile::the_default_host_matches_windows)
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
    #[flux_rs::spec(fn(&mut Self, Op, &[&[Cell]]) -> Vec<Cell>)]
    pub(super) fn each(&mut self, op: Op, arguments: &[&[Cell]]) -> Vec<Cell> {
        if self.exact && let (Op::MAD, &[left, right, last]) = (op, arguments) {
            let part = self.each(Op::MUL, &[left, right]);
            return self.each(Op::ADD, &[&part, last]);
        }
        let kept = self.saturate || self.exact && op.rounds() && op != Op::DIV;
        if !kept && let Some(made) = self.reformed(op, arguments) {
            return marked(op, arguments, made);
        }
        let made = self.direct(op, arguments);
        marked(op, arguments, made)
    }

    /// 書かれた `mad`。
    ///
    /// # 契約
    /// - 後: 書かれた `mad` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, [&[Cell]; 3]) -> Vec<Cell>)]
    pub(super) fn mad(&mut self, arguments: [&[Cell]; 3]) -> Vec<Cell> {
        if self.exact { self.direct(Op::MAD, &arguments) } else { self.each(Op::MAD, &arguments) }
    }
}
