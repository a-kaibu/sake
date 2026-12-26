//! 和と積を、同じ値ごとにまとめる。

use sake_num::{Absent, OrAbsent as _};

use crate::lower::build::Builder;
use crate::lower::code::{Cell, Op};

/// 1 小数。
const ONE: Cell = Cell::real(1.0);

/// 掛け算で表す累乗の、命令の数の上限。
const LONGEST: u32 = 8;

/// 長さを `width` に揃える。1つの成分は全部に配る。
///
/// # 契約
/// - 後: 長さを `width` に揃える。1つの成分は全部に配る @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Cell], usize) -> Vec<Cell>)]
pub(super) fn wide(cells: &[Cell], width: usize) -> Vec<Cell> {
    if cells.len() == width { cells.to_vec() } else { vec![Cell::at(cells, 0); width] }
}

/// 全部が書かれた値か。
///
/// # 契約
/// - 後: 全部が書かれた値なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Cell]) -> bool)]
pub(super) fn fixed(cells: &[Cell]) -> bool {
    cells.iter().all(|cell| cell.as_word().is_some())
}

/// 書かれた全部の成分が小数 `value` か。
///
/// # 契約
/// - 後: 書かれた全部の成分が小数 `value` なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Cell], f32) -> bool)]
pub(super) fn equals(cells: &[Cell], value: f32) -> bool {
    cells.iter().all(|cell| cell.as_real() == Some(value))
}

impl Builder {
    /// 小数の成分 `cell` を、値と、それに掛ける数に分ける。
    ///
    /// # 契約
    /// - 後: 小数の成分 `cell` を、値と、それに掛ける数に分ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Cell) -> (Cell, f32))]
    fn scaled(&self, cell: Cell) -> (Cell, f32) {
        let sign = if cell.negative { -1.0 } else { 1.0 };
        let own = Cell { negative: false, ..cell };
        let (base, scale) = match self.origin(own) {
            Some((Op::MUL, parts)) => match *parts.as_slice() {
                [base, by] => by.as_real().map(|by| (base, by)).absent(Absent::NotFound, (own, 1.0)),
                _ => (own, 1.0),
            },
            Some((Op::ADD, parts)) if parts.first() == parts.get(1) => parts.first().map(|&base| (base, 2.0)).absent(Absent::Empty, (own, 1.0)),
            _ => (own, 1.0),
        };
        if base.negative { (Cell { negative: false, ..base }, -scale * sign) } else { (base, scale * sign) }
    }

    /// 整数の成分 `cell` を、値と、それに掛ける数に分ける。
    ///
    /// # 契約
    /// - 後: 整数の成分 `cell` を、値と、それに掛ける数に分ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Cell) -> (Cell, u32))]
    fn counted(&self, cell: Cell) -> (Cell, u32) {
        let own = Cell { negative: false, ..cell };
        let (base, scale) = match self.origin(own) {
            Some((op @ (Op::IMUL | Op::ISHL), parts)) => match *parts.as_slice() {
                [base, by] => by.as_word().map(|by| (base, if op == Op::IMUL { by } else { 1_u32.wrapping_shl(by) })).absent(Absent::NotFound, (own, 1)),
                _ => (own, 1),
            },
            _ => (own, 1),
        };
        if cell.negative == base.negative { (Cell { negative: false, ..base }, scale) } else { (Cell { negative: false, ..base }, scale.wrapping_neg()) }
    }

    /// 同じ値の何倍かどうしの和。値が違えば無い。
    ///
    /// # 契約
    /// - 拒む: 値が違えば `None`
    /// - 後: 同じ値の何倍かどうしの和 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    fn alike(&mut self, op: Op, left: &[Cell], right: &[Cell]) -> Option<Vec<Cell>> {
        let mut bases = Vec::new();
        let mut scales = Vec::new();
        let mut plain = true;
        for (&own, &other) in left.iter().zip(right) {
            if own.as_word().is_some() || other.as_word().is_some() {
                return None;
            }
            let (own, other, scale, single) = if op == Op::ADD {
                let ((own, first), (other, second)) = (self.scaled(own), self.scaled(other));
                (own, other, Cell::real(first + second), first == 1.0 && second == 1.0)
            } else {
                let ((own, first), (other, second)) = (self.counted(own), self.counted(other));
                (own, other, Cell::word(first.wrapping_add(second)), false)
            };
            if own != other {
                return None;
            }
            plain &= single;
            bases.push(own);
            scales.push(scale);
        }
        let times = if op == Op::ADD { Op::MUL } else { Op::IMUL };
        Some(if plain { self.direct(op, &[left, right]) } else { self.each(times, &[&bases, &scales]) })
    }

    /// 和。同じ値の項はまとめる。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 和。同じ値の項はまとめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    pub(super) fn summed(&mut self, op: Op, left: &[Cell], right: &[Cell]) -> Option<Vec<Cell>> {
        let width = left.len().max(right.len());
        let (left, right) = (wide(left, width), wide(right, width));
        if let Some(made) = self.alike(op, &left, &right) {
            return Some(made);
        }
        [(&left, &right), (&right, &left)].into_iter().find_map(|(whole, one)| {
            if op == Op::ADD && one.iter().any(|&cell| self.scaled(cell).1.abs() != 1.0) {
                return None;
            }
            let parts = self.parts(op, whole)?;
            let [first, second] = parts.as_slice() else { return None };
            if let Some(made) = self.alike(op, first, one) {
                return Some(self.each(op, &[&made, second]));
            }
            let made = self.alike(op, second, one)?;
            Some(self.each(op, &[first, &made]))
        })
    }

    /// 全部の成分が、値の同じ数の累乗なら、その値と数。
    ///
    /// # 契約
    /// - 後: 全部の成分が、値の同じ数の累乗なら、その値と数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, &[Cell]) -> (Vec<Cell>, u32))]
    fn powered(&self, cells: &[Cell]) -> (Vec<Cell>, u32) {
        let all: Option<Vec<(Cell, u32)>> = cells.iter().map(|cell| cell.lane().filter(|_| cell.bare()).and_then(|lane| self.powers.get(&lane)).copied()).collect();
        match all {
            Some(all) if all.iter().all(|own| Some(own.1) == all.first().map(|first| first.1)) => {
                (all.iter().map(|own| own.0).collect(), all.first().map(|own| own.1).absent(Absent::Empty, 1))
            }
            _ => (cells.to_vec(), 1),
        }
    }

    /// 積。同じ値の累乗はまとめ、割った数を掛ければ消す。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 積。同じ値の累乗はまとめ、割った数を掛ければ消す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    pub(super) fn multiplied(&mut self, left: &[Cell], right: &[Cell]) -> Option<Vec<Cell>> {
        if fixed(left) || fixed(right) {
            return None;
        }
        let width = left.len().max(right.len());
        let (left, right) = (wide(left, width), wide(right, width));
        if left == right && let Some(own) = self.parts(Op::RSQ, &left).filter(|own| own.len() == 1).and_then(|own| own.first().cloned()) {
            return Some(self.each(Op::DIV, &[&[ONE], &own]));
        }
        if let Some(made) = self.gained(&left, &right) {
            return Some(made);
        }
        if let Some(made) = self.rejoined(&left, &right) { Some(made) } else { self.rejoined(&right, &left) }
    }

    /// 割り算か掛け算の答え `whole` と `one` の積。まとめられなければ無い。
    ///
    /// # 契約
    /// - 拒む: まとめられなければ `None`
    /// - 後: 同じ数で割った答えなら割られる数、同じ数の累乗を含む積なら一つにまとめた積 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    fn rejoined(&mut self, whole: &[Cell], one: &[Cell]) -> Option<Vec<Cell>> {
        if let Some((own, by)) = self.halves(Op::DIV, whole)
            && by == one
        {
            return Some(own);
        }
        let (first, second) = self.halves(Op::MUL, whole)?;
        if fixed(&first) || fixed(&second) {
            return None;
        }
        if let Some(made) = self.gained(&first, one) {
            return Some(self.each(Op::MUL, &[&made, &second]));
        }
        let made = self.gained(&second, one)?;
        Some(self.each(Op::MUL, &[&first, &made]))
    }

    /// 値を二つ読む命令 `op` の答え `whole` の、読んだ二つの値。
    ///
    /// # 契約
    /// - 拒む: `op` の答えでないか、読む値が二つでなければ `None`
    /// - 後: 命令の読んだ順の二つの値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Op, &[Cell]) -> Option<(Vec<Cell>, Vec<Cell>)>)]
    fn halves(&self, op: Op, whole: &[Cell]) -> Option<(Vec<Cell>, Vec<Cell>)> {
        let mut parts = self.parts(op, whole)?;
        if parts.len() != 2 {
            return None;
        }
        let second = parts.pop()?;
        Some((parts.pop()?, second))
    }

    /// 同じ値の累乗どうしの積。値が違えば無い。
    ///
    /// # 契約
    /// - 拒む: 値が違えば `None`
    /// - 後: 同じ値の累乗どうしの積 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    fn gained(&mut self, left: &[Cell], right: &[Cell]) -> Option<Vec<Cell>> {
        let ((base, own), (other, more)) = (self.powered(left), self.powered(right));
        (base == other).then(|| self.power(&base, own.saturating_add(more), false))
    }

    /// 掛け算だけで表した `cells` の `count` 乗。`rising` なら低い桁から掛ける。
    ///
    /// # 契約
    /// - 後: 掛け算だけで表した `cells` の `count` 乗。`rising` なら低い桁から掛ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], u32, bool) -> Vec<Cell>)]
    fn power(&mut self, cells: &[Cell], count: u32, rising: bool) -> Vec<Cell> {
        if rising {
            let mut square = cells.to_vec();
            let mut whole: Option<Vec<Cell>> = None;
            let mut rest = count;
            while rest != 0 {
                if rest & 1 == 1 {
                    whole = Some(self.times(square.clone(), whole));
                }
                rest >>= 1;
                if rest != 0 {
                    square = self.direct(Op::MUL, &[&square, &square]);
                }
            }
            return whole.absent_with(Absent::Omitted, || vec![ONE; cells.len()]);
        }
        let mut squares = vec![cells.to_vec()];
        for _ in 0..count.checked_ilog2().absent(Absent::OutOfRange, 0) {
            let last = squares.last().cloned().absent_default(Absent::Empty);
            squares.push(self.direct(Op::MUL, &[&last, &last]));
        }
        let mut whole: Option<Vec<Cell>> = None;
        for (at, own) in squares.into_iter().enumerate().rev() {
            if count >> at & 1 == 1 {
                whole = Some(self.times(own, whole));
            }
        }
        let made = whole.absent_with(Absent::Omitted, || vec![ONE; cells.len()]);
        for (cell, &base) in made.iter().zip(cells) {
            if count > 1
                && let Some(lane) = cell.lane()
            {
                self.powers.insert(lane, (base, count));
            }
        }
        made
    }

    /// これまでの積 `whole` に `own` を掛ける。
    ///
    /// # 契約
    /// - 後: 積が無ければ `own`、あれば `own` を先に読む掛け算の答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Vec<Cell>, Option<Vec<Cell>>) -> Vec<Cell>)]
    fn times(&mut self, own: Vec<Cell>, whole: Option<Vec<Cell>>) -> Vec<Cell> {
        let Some(whole) = whole else { return own };
        self.direct(Op::MUL, &[&own, &whole])
    }

    /// `cells` の `power` 乗を、掛け算と割り算で表した答え。命令が多くなれば無い。
    ///
    /// # 契約
    /// - 拒む: 命令が多くなれば `None`
    /// - 後: `cells` の `power` 乗を、掛け算と割り算で表した答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], f32) -> Option<Vec<Cell>>)]
    pub(super) fn raised(&mut self, cells: &[Cell], power: f32) -> Option<Vec<Cell>> {
        if power.abs() == 0.5 {
            let own = self.each(Op::RSQ, &[cells]);
            return Some(if power < 0.0 { own } else { self.each(Op::DIV, &[&[ONE], &own]) });
        }
        if power.fract() != 0.0 || power.abs() > 65536.0 {
            return None;
        }
        let count = crate::numbers::truncate_unsigned(f64::from(power.abs()));
        if count.checked_ilog2().absent(Absent::OutOfRange, 0).saturating_add(count.count_ones()) > LONGEST.saturating_add(1) {
            return None;
        }
        let whole = self.power(cells, count, true);
        Some(if power < 0.0 { self.each(Op::DIV, &[&[ONE], &whole]) } else { whole })
    }

    /// `cells` の `by` 乗。
    ///
    /// # 契約
    /// - 後: `cells` の `by` 乗 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(super) fn power_of(&mut self, cells: &[Cell], by: &[Cell]) -> Vec<Cell> {
        if let Some(power) = by.first().and_then(|cell| cell.as_real())
            && equals(by, power)
            && !(fixed(cells) && power.fract() != 0.0)
            && let Some(made) = self.raised(cells, power)
        {
            return made;
        }
        if equals(cells, 0.0) && !fixed(by) {
            return vec![Cell::word(0); cells.len().max(by.len())];
        }
        let Some((test, yes, no)) = self.arms(cells) else { return self.logged(cells, by) };
        let (yes, no) = (self.logged(&yes, by), self.logged(&no, by));
        self.each(Op::MOVC, &[&test, &yes, &no])
    }

    /// 決まった二つの値から選んだ `cells` の、条件と二つの値。
    ///
    /// # 契約
    /// - 拒む: 選ぶ命令の答えでないか、値が決まっていなければ `None`
    /// - 後: MOVC の三つの値か、真偽の覆いを掛けた AND なら条件と値と 0 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, &[Cell]) -> Option<(Vec<Cell>, Vec<Cell>, Vec<Cell>)>)]
    fn arms(&self, cells: &[Cell]) -> Option<(Vec<Cell>, Vec<Cell>, Vec<Cell>)> {
        if let Some(mut parts) = self.parts(Op::MOVC, cells)
            && parts.len() == 3
            && let (Some(no), Some(yes), Some(test)) = (parts.pop(), parts.pop(), parts.pop())
            && fixed(&yes)
            && fixed(&no)
        {
            return Some((test, yes, no));
        }
        let (test, yes) = self.halves(Op::AND, cells)?;
        for &cell in &test {
            if !self.masked(cell) {
                return None;
            }
        }
        if fixed(&yes) { Some((test, yes, vec![Cell::word(0); cells.len()])) } else { None }
    }

    /// 対数を経た累乗。
    ///
    /// # 契約
    /// - 後: 対数を経た累乗 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    fn logged(&mut self, cells: &[Cell], by: &[Cell]) -> Vec<Cell> {
        let own = self.each(Op::LOG, &[cells]);
        let own = self.each(Op::MUL, &[&own, by]);
        self.each(Op::EXP, &[&own])
    }
}
