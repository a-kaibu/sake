//! 冪と対数の書き直し。
use super::*;

impl Builder {
    /// 掛け算だけで表した `cells` の `count` 乗。`rising` なら低い桁から掛ける。
    ///
    /// # 契約
    /// - 後: 掛け算だけで表した `cells` の `count` 乗。`rising` なら低い桁から掛ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell], u32, bool) -> Vec<Cell>)]
    pub(super) fn power(&mut self, cells: &[Cell], count: u32, rising: bool) -> Vec<Cell> {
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
    #[flux_rs::spec(fn(&mut Self, Vec<Cell>, Option<Vec<Cell>>) -> Vec<Cell>)]
    pub(super) fn times(&mut self, own: Vec<Cell>, whole: Option<Vec<Cell>>) -> Vec<Cell> {
        let Some(whole) = whole else { return own };
        self.direct(Op::MUL, &[&own, &whole])
    }

    /// `cells` の `power` 乗を、掛け算と割り算で表した答え。命令が多くなれば無い。
    ///
    /// # 契約
    /// - 拒む: 命令が多くなれば `None`
    /// - 後: `cells` の `power` 乗を、掛け算と割り算で表した答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &[Cell], f32) -> Option<Vec<Cell>>)]
    pub(in crate::lower) fn raised(&mut self, cells: &[Cell], power: f32) -> Option<Vec<Cell>> {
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
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(in crate::lower) fn power_of(&mut self, cells: &[Cell], by: &[Cell]) -> Vec<Cell> {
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
    #[flux_rs::spec(fn(&Self, &[Cell]) -> Option<(Vec<Cell>, Vec<Cell>, Vec<Cell>)>)]
    pub(super) fn arms(&self, cells: &[Cell]) -> Option<(Vec<Cell>, Vec<Cell>, Vec<Cell>)> {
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
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(super) fn logged(&mut self, cells: &[Cell], by: &[Cell]) -> Vec<Cell> {
        let own = self.each(Op::LOG, &[cells]);
        let own = self.each(Op::MUL, &[&own, by]);
        self.each(Op::EXP, &[&own])
    }
}
