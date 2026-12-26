//! 命令の組を、別の命令の組にまとめ直す。

use crate::lower::algebra::{equals, fixed, wide};
use crate::lower::build::Builder;
use crate::lower::code::{Cell, Op};

/// 0
const ZERO: Cell = Cell::word(0);

/// 符号を変える。
///
/// # 契約
/// - 後: 符号を変える @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Cell]) -> Vec<Cell>)]
fn minus(cells: &[Cell]) -> Vec<Cell> {
    cells.iter().map(|cell| cell.negate()).collect()
}

impl Builder {
    /// 全部の成分が命令 `op` の答えなら、引数ごとの成分。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 全部の成分が命令 `op` の答えなら、引数ごとの成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Op, &[Cell]) -> Option<Vec<Vec<Cell>>>)]
    pub(super) fn parts(&self, op: Op, cells: &[Cell]) -> Option<Vec<Vec<Cell>>> {
        let origins: Vec<Vec<Cell>> =
            cells.iter().map(|&cell| self.origin(cell).filter(|own| own.0 == op).map(|own| own.1)).collect::<Option<_>>()?;
        let count = origins.first()?.len();
        Some((0..count).map(|at| origins.iter().filter_map(|own| own.get(at)).copied().collect()).collect())
    }

    /// 全部の成分が、引数が 1 つの命令 `op` の答えなら、その引数の成分。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 全部の成分が、引数が 1 つの命令 `op` の答えなら、その引数の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Op, &[Cell]) -> Option<Vec<Cell>>)]
    fn lone(&self, op: Op, cells: &[Cell]) -> Option<Vec<Cell>> {
        let mut parts = self.parts(op, cells)?.into_iter();
        let own = parts.next()?;
        parts.next().is_none().then_some(own)
    }

    /// 全部の成分が、引数が 2 つの命令 `op` の答えなら、左右の成分。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 全部の成分が、引数が 2 つの命令 `op` の答えなら、左右の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Op, &[Cell]) -> Option<(Vec<Cell>, Vec<Cell>)>)]
    fn sides(&self, op: Op, cells: &[Cell]) -> Option<(Vec<Cell>, Vec<Cell>)> {
        let mut parts = self.parts(op, cells)?.into_iter();
        let made = (parts.next()?, parts.next()?);
        parts.next().is_none().then_some(made)
    }

    /// 全部の成分が、値と書かれた値の `op` なら、その2つ。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 全部の成分が、値と書かれた値の `op` なら、その2つ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Op, &[Cell]) -> Option<(Vec<Cell>, Vec<Cell>)>)]
    fn offset(&self, op: Op, cells: &[Cell]) -> Option<(Vec<Cell>, Vec<Cell>)> {
        if let Some((own, other)) = self.sides(op, cells)
            && fixed(&other)
            && !fixed(&own)
        {
            return Some((own, other));
        }
        if op == Op::IMUL
            && let Some((own, by)) = self.sides(Op::ISHL, cells)
            && fixed(&by)
        {
            return Some((own, by.iter().filter_map(|cell| cell.as_word()).map(|by| Cell::word(1_u32.wrapping_shl(by))).collect()));
        }
        if op == Op::MUL
            && let Some((own, other)) = self.sides(Op::ADD, cells)
            && own == other
        {
            return Some((own, vec![Cell::real(2.0); other.len()]));
        }
        None
    }

    /// 書かれた値を最後に掛け、足す形。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 書かれた値を最後に掛け、足す形 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    fn postponed(&mut self, op: Op, left: &[Cell], right: &[Cell]) -> Option<Vec<Cell>> {
        if fixed(left) && fixed(right) {
            return None;
        }
        if fixed(left) {
            return self.postponed(op, right, left);
        }
        let width = left.len().max(right.len());
        let (left, right) = (wide(left, width), wide(right, width));
        if fixed(&right) {
            let (own, first) = self.offset(op, &left)?;
            let whole = self.each(op, &[&first, &right]);
            return Some(self.each(op, &[&own, &whole]));
        }
        let split = |own: &Self, cells: &[Cell]| own.offset(op, &cells.iter().map(|&cell| Cell { negative: false, ..cell }).collect::<Vec<_>>()).is_some();
        if op == Op::ADD && [(&left, &right), (&right, &left)].iter().any(|(own, other)| self.offset(op, own).is_some() && other.iter().all(|cell| cell.negative) && split(self, other)) {
            return None;
        }
        let (own, other) = match (self.offset(op, &left), self.offset(op, &right)) {
            (Some((own, first)), Some((other, second))) => {
                let whole = self.each(op, &[&first, &second]);
                (self.each(op, &[&own, &other]), whole)
            }
            (Some((own, first)), None) => (self.each(op, &[&own, &right]), first),
            (None, Some((other, second))) => (self.each(op, &[&left, &other]), second),
            (None, None) => return None,
        };
        Some(self.each(op, &[&own, &other]))
    }

    /// 命令 `op` を、軽い命令の組にした答え。できなければ無い。
    ///
    /// # 契約
    /// - 拒む: できなければ `None`
    /// - 後: 命令 `op` を、軽い命令の組にした答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, &[&[Cell]]) -> Option<Vec<Cell>>)]
    pub(super) fn reformed(&mut self, op: Op, arguments: &[&[Cell]]) -> Option<Vec<Cell>> {
        match (op, arguments) {
            (Op::MUL, &[left, right]) => self.multiplied(left, right).or_else(|| self.postponed(op, left, right)),
            (Op::ADD | Op::IADD, &[left, right]) => {
                if op == Op::IADD && let Some(made) = self.counting(left, right) {
                    return Some(made);
                }
                self.postponed(op, left, right).or_else(|| self.summed(op, left, right))
            }
            (Op::AND | Op::OR, &[left, right]) => {
                let made = self.postponed(op, left, right);
                made.or_else(|| self.banded(op, left, right))
            }
            (Op::IMUL, &[left, right]) => self.postponed(op, left, right).or_else(|| {
                let shift = right.first()?.as_word().filter(|value| value.is_power_of_two())?.trailing_zeros();
                (shift != 0 && right.iter().all(|cell| Some(cell) == right.first())).then(|| self.banded(Op::ISHL, left, &[Cell::word(shift)]))?
            }),
            (Op::INEG, &[own]) => {
                let (left, right) = self.sides(Op::IADD, own)?;
                let minus = |cells: &[Cell]| -> Vec<Cell> { cells.iter().map(|cell| cell.minus()).collect() };
                Some(self.each(Op::IADD, &[&minus(&left), &minus(&right)]))
            }
            (Op::DIV, &[left, right]) => {
                if equals(left, 1.0) && let Some((one, own)) = self.sides(Op::DIV, right) && equals(&one, 1.0) {
                    return Some(own);
                }
                if self.exact {
                    return None;
                }
                let over: Vec<Cell> = right.iter().map(|cell| cell.as_real().map(f32::recip).filter(|over| over.is_normal()).map(Cell::real)).collect::<Option<_>>()?;
                (!fixed(left)).then(|| self.each(Op::MUL, &[left, &over]))
            }
            (Op::LT | Op::GE, &[left, right]) if fixed(right) => {
                if equals(right, 0.0) && left.iter().all(|&cell| self.square(cell)) {
                    return Some(vec![Cell::word(if op == Op::GE { u32::MAX } else { 0 }); left.len()]);
                }
                let (own, first) = self.offset(Op::MUL, left)?;
                let over: Vec<Cell> = first.iter().map(|cell| cell.as_real().filter(|&value| value > 0.0).map(|value| Cell::real(value.recip()))).collect::<Option<_>>()?;
                let right = self.each(Op::MUL, &[right, &over]);
                Some(self.each(op, &[&own, &right]))
            }
            (Op::ROUND_NE | Op::ROUND_NI | Op::ROUND_PI | Op::ROUND_Z, &[own]) if !fixed(own) && own.iter().all(|&cell| self.integral(cell)) => Some(own.to_vec()),
            (Op::MAX, &[left, right]) if equals(right, 0.0) => {
                let (own, high) = self.sides(Op::MIN, left)?;
                equals(&high, 1.0).then(|| self.clamped(Op::MOV, &[&own]))
            }
            (Op::MIN, &[left, right]) if equals(right, 1.0) => {
                let (own, low) = self.sides(Op::MAX, left)?;
                equals(&low, 0.0).then(|| self.clamped(Op::MOV, &[&own]))
            }
            (Op::MAX | Op::MIN, &[left, right]) if fixed(right) => {
                let (own, first) = self.offset(op, left)?;
                let whole = self.each(op, &[&first, right]);
                Some(self.each(op, &[&own, &whole]))
            }
            (Op::FRC, &[own]) => {
                let (own, whole) = self.offset(Op::ADD, own)?;
                whole.iter().all(|cell| cell.as_real().is_some_and(|value| value.fract() == 0.0)).then(|| self.each(Op::FRC, &[&own]))
            }
            (Op::MAD, &[left, right, last]) if equals(left, 1.0) || equals(right, 1.0) => {
                let own = if equals(left, 1.0) { right } else { left };
                Some(self.each(Op::ADD, &[own, last]))
            }
            (Op::ISHL | Op::ISHR | Op::USHR, &[left, right]) => self.shifted(op, left, right).or_else(|| self.banded(op, left, right)),
            (Op::XOR, &[left, right]) => self.postponed(op, left, right),
            (Op::NOT, &[own]) => self.lone(Op::NOT, own),
            (Op::EXP, &[own]) => {
                if let Some(own) = self.lone(Op::LOG, own) {
                    return Some(own);
                }
                let (own, power) = self.offset(Op::MUL, own)?;
                let own = self.lone(Op::LOG, &own)?;
                let value = power.first()?.as_real().filter(|&value| equals(&power, value))?;
                self.raised(&own, value)
            }
            (Op::LOG, &[own]) => self.lone(Op::EXP, own),
            (Op::SQRT, &[own]) => {
                let (own, other) = self.sides(Op::MUL, own)?;
                (own == other).then(|| own.iter().map(|cell| cell.positive()).collect())
            }
            (Op::MOVC, &[test, yes, no]) => self.chosen(test, yes, no),
            _ => None,
        }
    }

    /// 続けてずらす命令を1つにした答え。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 続けてずらす命令を1つにした答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    fn shifted(&mut self, op: Op, left: &[Cell], right: &[Cell]) -> Option<Vec<Cell>> {
        let small = |cells: &[Cell]| -> Option<Vec<u32>> { cells.iter().map(|cell| cell.as_word().filter(|&by| by < 32)).collect() };
        let by = small(right)?;
        let whole = |first: &[u32]| -> Option<Vec<u32>> { first.iter().enumerate().map(|(at, &own)| Some(own.saturating_add(*by.get(at).or(by.first())?))).collect() };
        if let Some((own, first)) = self.sides(op, left) {
            let sum: Vec<Cell> = whole(&small(&first)?)?.into_iter().map(|own| (own < 32).then_some(Cell::word(own))).collect::<Option<_>>()?;
            return Some(self.each(op, &[&own, &sum]));
        }
        if op != Op::ISHL {
            return None;
        }
        let (own, down) = self.sides(Op::USHR, left).or_else(|| self.sides(Op::ISHR, left))?;
        let first = by.first()?;
        let same = by.iter().chain(&small(&down)?).all(|own| own == first);
        same.then(|| self.each(Op::AND, &[&own, &[Cell::word(u32::MAX.wrapping_shl(*first))]]))
    }

    /// 比べた答え `test` で選ぶ命令を、軽くした答え。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 比べた答え `test` で選ぶ命令を、軽くした答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    fn chosen(&mut self, test: &[Cell], yes: &[Cell], no: &[Cell]) -> Option<Vec<Cell>> {
        let origins: Vec<(Op, Vec<Cell>)> = test.iter().map(|&cell| self.origin(cell)).collect::<Option<_>>()?;
        let from = origins.first()?.0;
        let parts = self.parts(from, test)?;
        let [low, high] = parts.as_slice() else { return None };
        let empty = |cells: &[Cell]| cells.iter().all(|cell| cell.as_word() == Some(0));
        match from {
            Op::IEQ if empty(high) => return Some(self.each(Op::MOVC, &[low, no, yes])),
            Op::INE if empty(high) => return Some(self.each(Op::MOVC, &[low, yes, no])),
            Op::EQ | Op::IEQ if empty(yes) && !empty(no) => {
                let other = self.each(if from == Op::EQ { Op::NE } else { Op::INE }, &[low, high]);
                return Some(self.each(Op::MOVC, &[&other, no, yes]));
            }
            _ => {}
        }
        let (least, most) = match from {
            Op::LT | Op::GE => (Op::MIN, Op::MAX),
            Op::ILT | Op::IGE => (Op::IMIN, Op::IMAX),
            Op::ULT | Op::UGE => (Op::UMIN, Op::UMAX),
            _ => return None,
        };
        let (least, most) = if matches!(from, Op::GE | Op::IGE | Op::UGE) { (most, least) } else { (least, most) };
        if low == high {
            None
        } else if low == no && high == yes {
            Some(self.each(most, &[yes, no]))
        } else {
            (low == yes && high == no).then(|| self.each(least, &[yes, no]))
        }
    }

    /// 真なら 1 の値に、書かれた値を足す形。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 真なら 1 の値に、書かれた値を足す形 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    fn counting(&mut self, left: &[Cell], right: &[Cell]) -> Option<Vec<Cell>> {
        let parts = self.parts(Op::AND, left)?;
        let [test, one] = parts.as_slice() else { return None };
        if !fixed(right) || !fixed(one) || !test.iter().all(|&cell| self.masked(cell)) {
            return None;
        }
        let yes = self.each(Op::IADD, &[one, right]);
        Some(self.each(Op::MOVC, &[test, &yes, right]))
    }

    /// 小数の成分 `cell` が、2乗か。
    ///
    /// # 契約
    /// - 後: 小数の成分 `cell` が、2乗なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Cell) -> bool)]
    pub(super) fn square(&self, cell: Cell) -> bool {
        self.origin(cell).is_some_and(|(op, parts)| op == Op::MUL && parts.first() == parts.get(1))
    }

    /// 小数の成分 `cell` が、整数か。
    ///
    /// # 契約
    /// - 後: 小数の成分 `cell` が、整数なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Cell) -> bool)]
    fn integral(&self, cell: Cell) -> bool {
        if let Some(value) = cell.as_real() {
            return value.fract() == 0.0;
        }
        self.origin(Cell { negative: false, absolute: false, ..cell }).is_some_and(|(op, parts)| match op {
            Op::ITOF | Op::UTOF | Op::ROUND_NE | Op::ROUND_NI | Op::ROUND_PI | Op::ROUND_Z => true,
            Op::ADD | Op::MUL => parts.iter().all(|&cell| self.integral(cell)),
            _ => false,
        })
    }

    /// 小数の成分 `cell` が、0 から 1 に収まるか。
    ///
    /// # 契約
    /// - 後: 小数の成分 `cell` が、0 から 1 に収まるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Cell) -> bool)]
    pub(super) fn unit(&self, cell: Cell) -> bool {
        let held = |cell: Cell| cell.lane().is_some_and(|(value, _)| self.limited(value));
        cell.bare() && (held(cell) || self.origin(cell).is_some_and(|(op, parts)| match *parts.as_slice() {
            [own, one] if op == Op::ADD => own.negative && !own.absolute && held(own) && one.as_real() == Some(1.0),
            _ => false,
        }))
    }

    /// 内積。書かれた 0 の成分は読まない。
    ///
    /// # 契約
    /// - 後: 内積。書かれた 0 の成分は読まない @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(super) fn inner(&mut self, left: &[Cell], right: &[Cell]) -> Vec<Cell> {
        let zero = |cell: &Cell| cell.as_real() == Some(0.0);
        let kept: Vec<(Cell, Cell)> = left.iter().copied().zip(right.iter().copied()).filter(|(own, other)| !zero(own) && !zero(other)).collect();
        let (left, right): (Vec<Cell>, Vec<Cell>) = kept.into_iter().unzip();
        match left.len() {
            0 => vec![ZERO],
            1 => self.each(Op::MUL, &[&left, &right]),
            2 => self.joined(Op::DP2, 1, &[&left, &right]),
            3 => self.joined(Op::DP3, 1, &[&left, &right]),
            _ => self.joined(Op::DP4, 1, &[&left, &right]),
        }
    }

    /// 差。同じ値どうしなら 0。
    ///
    /// # 契約
    /// - 後: 差。同じ値どうしなら 0 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(super) fn less(&mut self, left: &[Cell], right: &[Cell]) -> Vec<Cell> {
        if left == right && !self.exact { vec![ZERO; left.len()] } else { self.each(Op::ADD, &[left, &minus(right)]) }
    }
}
