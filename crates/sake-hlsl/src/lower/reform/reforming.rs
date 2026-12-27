//! 式の形の組み直し。
use super::*;

impl Builder {
    /// 命令 `op` を、軽い命令の組にした答え。できなければ無い。
    ///
    /// # 契約
    /// - 拒む: できなければ `None`
    /// - 後: 命令 `op` を、軽い命令の組にした答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Op, &[&[Cell]]) -> Option<Vec<Cell>>)]
    pub(in crate::lower) fn reformed(&mut self, op: Op, arguments: &[&[Cell]]) -> Option<Vec<Cell>> {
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
}
