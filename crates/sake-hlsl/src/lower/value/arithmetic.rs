//! 単項と二項の演算の値。
use super::*;

impl Lower<'_> {
    /// 式 `target` の置き場に `cells` を書く。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 式 `target` の置き場に `cells` を書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Expr, &[Cell]) -> Result<(), Stuck>)]
    pub(in crate::lower) fn assign(&mut self, target: &Expr, cells: &[Cell]) -> Result<(), Stuck> {
        if let Node::Convert(own) = &target.node {
            let cells = self.convert(cells.to_vec(), &target.kind, &own.kind);
            return self.assign(own, &cells);
        }
        if let Some(spot) = self.spot(target)? {
            return self.store(&spot, cells);
        }
        if Self::written(target) {
            return Err(Stuck::Refused(Refusal::ResourceWrite));
        }
        Err(self.wrong(target.place, "X3500", UNWRITTEN.to_owned()))
    }

    /// 1つの式の演算。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 1つの式の演算 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Unary, &Expr) -> Result<Vec<Cell>, Stuck>)]
    pub(super) fn unary(&mut self, operator: Unary, own: &Expr) -> Result<Vec<Cell>, Stuck> {
        let cells = self.read(own)?;
        Ok(match (operator, sort_of(&own.kind)) {
            (Unary::Plus, _) => cells,
            (Unary::Minus, Sort::Real) => cells.into_iter().map(Cell::negate).collect(),
            (Unary::Minus, Sort::Bool | Sort::Int | Sort::Uint) => self.build.each(Op::INEG, &[&cells]),
            (Unary::Not, _) => {
                if cells.iter().all(|&cell| self.build.masked(cell)) {
                    self.build.each(Op::NOT, &[&cells])
                } else {
                    self.build.each(Op::IEQ, &[&cells, &[Cell::word(0)]])
                }
            }
            (Unary::Invert, _) => self.build.each(Op::NOT, &[&cells]),
        })
    }

    /// `++` と `--`。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 1 を足すか引いた値を置き場へ書き、前に付けば新しい値、後ろに付けば元の値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, bool, bool, &Expr) -> Result<Vec<Cell>, Stuck>)]
    pub(super) fn stepped(&mut self, grow: bool, after: bool, target: &Expr) -> Result<Vec<Cell>, Stuck> {
        let before = self.eval(target)?;
        let given = self.used(before.clone());
        let sort = sort_of(&target.kind);
        let one = if sort == Sort::Real { Cell::real(1.0) } else { Cell::word(1) };
        let operator = if grow { Binary::Add } else { Binary::Subtract };
        let exact = self.precise.target(target);
        let made = self.exactly(exact, &mut |own| Ok(own.binary(operator, sort, &given, &[one])))?;
        self.assign(target, &made)?;
        Ok(if after { before } else { made })
    }

    /// 2つの値の演算。
    ///
    /// # 契約
    /// - 後: 2つの値の演算 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Binary, Sort, &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(in crate::lower) fn binary(&mut self, operator: Binary, sort: Sort, left: &[Cell], right: &[Cell]) -> Vec<Cell> {
        let real = sort == Sort::Real;
        let uint = sort == Sort::Uint;
        let build = &mut self.build;
        match operator {
            Binary::Add => build.each(if real { Op::ADD } else { Op::IADD }, &[left, right]),
            Binary::Subtract if real => build.less(left, right),
            Binary::Subtract => build.each(Op::IADD, &[left, &right.iter().map(|cell| cell.minus()).collect::<Vec<_>>()]),
            Binary::Multiply => build.each(if real { Op::MUL } else { Op::IMUL }, &[left, right]),
            Binary::Divide if real => build.each(Op::DIV, &[left, right]),
            Binary::Divide if left == right => vec![Cell::word(1); left.len()],
            Binary::Divide if uint => self.divided(left, right)[0].clone(),
            Binary::Divide => self.quotient(left, right),
            Binary::Modulo if real => self.modulo(left, right),
            Binary::Modulo if uint => self.divided(left, right)[1].clone(),
            Binary::Modulo => self.remainder(left, right),
            Binary::Left => build.each(Op::ISHL, &[left, right]),
            Binary::Right => build.each(if uint { Op::USHR } else { Op::ISHR }, &[left, right]),
            Binary::Less => self.compared(sort, [Op::LT, Op::ILT, Op::ULT], left, right),
            Binary::More => self.compared(sort, [Op::LT, Op::ILT, Op::ULT], right, left),
            Binary::AtMost => self.compared(sort, [Op::GE, Op::IGE, Op::UGE], right, left),
            Binary::AtLeast => self.compared(sort, [Op::GE, Op::IGE, Op::UGE], left, right),
            Binary::Same => self.compared(sort, [Op::EQ, Op::IEQ, Op::IEQ], left, right),
            Binary::Differ => self.compared(sort, [Op::NE, Op::INE, Op::INE], left, right),
            Binary::And => build.each(Op::AND, &[left, right]),
            Binary::Exclusive => build.each(Op::XOR, &[left, right]),
            Binary::Or => build.each(Op::OR, &[left, right]),
            Binary::Either if ![left, right].concat().iter().any(|&cell| build.masked(cell)) => build.each(Op::OR, &[left, right]),
            Binary::Both | Binary::Either => {
                let (left, right) = (self.logic(left), self.logic(right));
                self.build.each(if operator == Binary::Both { Op::AND } else { Op::OR }, &[&left, &right])
            }
        }
    }

    /// 比べる。`ops` は小数・符号のある整数・符号の無い整数の命令。
    ///
    /// # 契約
    /// - 後: 比べる。`ops` は小数・符号のある整数・符号の無い整数の命令 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Sort, [Op; 3], &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(super) fn compared(&mut self, sort: Sort, ops: [Op; 3], left: &[Cell], right: &[Cell]) -> Vec<Cell> {
        let [real, int, uint] = ops;
        let word = |cells: &[Cell]| cells.iter().all(|cell| cell.as_word().is_some());
        let (left, right) = if matches!(real, Op::EQ | Op::NE) && word(left) && !word(right) { (right, left) } else { (left, right) };
        match sort {
            Sort::Real => self.build.each(real, &[left, right]),
            Sort::Int => self.build.each(int, &[left, right]),
            Sort::Uint => self.build.each(uint, &[left, right]),
            Sort::Bool if left.iter().chain(right).all(|&cell| self.build.masked(cell)) => self.build.each(int, &[left, right]),
            Sort::Bool => {
                let own = self.build.each(Op::MOVC, &[left, &[Cell::word(1)], &[Cell::word(0)]]);
                let other = self.build.each(Op::MOVC, &[right, &[Cell::word(1)], &[Cell::word(0)]]);
                self.build.each(int, &[&own, &other])
            }
        }
    }

    /// 符号の無い整数の商と余り。
    ///
    /// # 契約
    /// - 後: 符号の無い整数の商と余り @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> [Vec<Cell>; 2])]
    pub(in crate::lower) fn divided(&mut self, left: &[Cell], right: &[Cell]) -> [Vec<Cell>; 2] {
        let powers: Option<Vec<u32>> = right.iter().map(|cell| cell.as_word().filter(|value| value.is_power_of_two())).collect();
        if let Some(powers) = powers {
            let shifts: Vec<Cell> = powers.iter().map(|value| Cell::word(value.trailing_zeros())).collect();
            let rest: Vec<Cell> = powers.iter().map(|value| Cell::word(value.wrapping_sub(1))).collect();
            return [self.build.each(Op::USHR, &[left, &shifts]), self.build.each(Op::AND, &[left, &rest])];
        }
        self.build.pair(Op::UDIV, &[left, right])
    }

    /// 整数の絶対値。
    ///
    /// # 契約
    /// - 後: 整数の絶対値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> Vec<Cell>)]
    pub(super) fn distance(&mut self, cells: &[Cell]) -> Vec<Cell> {
        let minus: Vec<Cell> = cells.iter().map(|cell| cell.minus()).collect();
        self.build.each(Op::IMAX, &[&minus, cells])
    }

    /// 符号のある整数の商。
    ///
    /// # 契約
    /// - 後: 符号のある整数の商 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(super) fn quotient(&mut self, left: &[Cell], right: &[Cell]) -> Vec<Cell> {
        let sign = self.build.each(Op::XOR, &[left, right]);
        let sign = self.build.each(Op::AND, &[&sign, &[SIGN]]);
        let (own, other) = (self.distance(left), self.distance(right));
        let [made, _] = self.divided(&own, &other);
        let minus = self.build.each(Op::INEG, &[&made]);
        self.build.each(Op::MOVC, &[&sign, &minus, &made])
    }

    /// 符号のある整数の余り。
    ///
    /// # 契約
    /// - 後: 符号のある整数の余り @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(super) fn remainder(&mut self, left: &[Cell], right: &[Cell]) -> Vec<Cell> {
        let known = right.iter().all(|cell| cell.as_word().is_some());
        let early = (known || left.len() == 1).then(|| self.build.each(Op::AND, &[left, &[SIGN]]));
        let (own, other) = (self.distance(left), self.distance(right));
        let [_, made] = self.divided(&own, &other);
        let minus = self.build.each(Op::INEG, &[&made]);
        let sign = early.absent_with(Absent::Omitted, || self.build.each(Op::AND, &[left, &[SIGN]]));
        self.build.each(Op::MOVC, &[&sign, &minus, &made])
    }

    /// 小数の余り。
    ///
    /// # 契約
    /// - 後: 小数の余り @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(super) fn modulo(&mut self, left: &[Cell], right: &[Cell]) -> Vec<Cell> {
        let flip = |cells: &[Cell]| -> Vec<Cell> { cells.iter().map(|cell| cell.negate()).collect() };
        let both = self.build.each(Op::MUL, &[left, right]);
        let same = self.build.each(Op::GE, &[&both, &flip(&both)]);
        let known: Option<Vec<Cell>> = right.iter().map(|cell| cell.as_real().map(|value| Cell::real(value.recip()))).collect();
        let over = known.map(|over| self.build.each(Op::MOVC, &[&same, &over, &flip(&over)]));
        let sized = self.build.each(Op::MOVC, &[&same, right, &flip(right)]);
        let over = over.absent_with(Absent::Omitted, || self.build.each(Op::DIV, &[&[Cell::real(1.0)], &sized]));
        let parts = self.build.each(Op::MUL, &[&over, left]);
        let rest = self.build.each(Op::FRC, &[&parts]);
        self.build.each(Op::MUL, &[&sized, &rest])
    }
}
