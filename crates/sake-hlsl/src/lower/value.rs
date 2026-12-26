//! 式の値。

use sake_num::{Absent, OrAbsent as _, host_len};
use crate::Refusal;
use sake_shader::preprocess::Place;
use crate::kinds::Shape;
use crate::tree::{Binary, Expr, Node, Unary};
use crate::lower::code::{Cell, Op};
use crate::lower::convert::{Sort, sort_of, word};
use crate::lower::layout;
use crate::lower::storage::{member, picked};
use crate::lower::{Lower, Note, Stuck};

/// 一番上のビット。
const SIGN: Cell = Cell::word(0x8000_0000);

/// 開いた繰り返しの中で、並びの外を選んだ誤りの文。
pub(super) const BEYOND: &str = "literal loop terminated early due to out of bounds array access";
/// 決まっていない成分に書く誤りの文。
pub(super) const UNWRITTEN: &str = "array reference cannot be used as an l-value; not natively addressable";

impl Lower<'_> {
    /// 式 `expr` の値。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 式 `expr` の値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr) -> Result<Vec<Cell>, Stuck>)]
    pub(super) fn eval(&mut self, expr: &Expr) -> Result<Vec<Cell>, Stuck> {
        let recast = matches!(expr.node, Node::Intrinsic("asint" | "asuint" | "asfloat", ..));
        let counts = !recast && matches!(expr.node, Node::Unary(..) | Node::Binary(..) | Node::Intrinsic(..));
        if !counts && !recast && !matches!(expr.node, Node::Step { .. } | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Call(..) | Node::Send(..) | Node::Method(..)) {
            return self.valued(expr);
        }
        let outer = core::mem::replace(&mut self.current, expr.place);
        let made = self.valued(expr)?;
        self.current = outer;
        Ok(if counts { self.strict(made) } else { made })
    }

    /// 式 `expr` の値。計算の位置は変えない。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 式 `expr` の値。計算の位置は変えない @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr) -> Result<Vec<Cell>, Stuck>)]
    fn valued(&mut self, expr: &Expr) -> Result<Vec<Cell>, Stuck> {
        match &expr.node {
            Node::Literal(value) | Node::Loose(value) => {
                let own = word(super::super::fold::cast(*value, expr.kind.as_number().ok_or(Stuck::Wrong)?.scalar));
                Ok(vec![own; layout::count(&expr.kind)])
            }
            Node::Text | Node::Null => Ok(Vec::new()),
            Node::Variable(_) => self.spotted(expr),
            Node::Member(own, at) => match self.placed(expr)? {
                Some(cells) => Ok(cells),
                None => self.membered(own, *at),
            },
            Node::Index(own, at) => self.indexed(expr, own, at),
            Node::Mips(own) => self.eval(own),
            Node::Level(..) => Err(Stuck::Refused(Refusal::ResourceValue)),
            Node::Pick(own, cells) => {
                let all = self.eval(own)?;
                Ok(cells.iter().filter_map(|&at| all.get(picked(&own.kind, at)).copied()).collect())
            }
            Node::Unary(operator, own) => self.unary(*operator, own),
            Node::Step { grow, after, target } => self.stepped(*grow, *after, target),
            Node::Binary(operator, left, right) => {
                let (own, other) = (self.read(left)?, self.read(right)?);
                let sort = if sort_of(&left.kind) == Sort::Bool { sort_of(&right.kind) } else { sort_of(&left.kind) };
                self.divisor(*operator, sort, &own, &other, expr.place);
                Ok(self.binary(*operator, sort, &own, &other))
            }
            Node::Assign(left, right) => {
                let exact = self.precise.target(left);
                let cells = self.exactly(exact, &mut |own| own.eval(right))?;
                let cells = if right.kind.as_array().is_some() { cells } else { self.passed(cells) };
                self.assign(left, &cells)?;
                Ok(cells)
            }
            Node::Modify(operator, left, right, kind) => {
                let exact = self.precise.target(left);
                let made = self.exactly(exact, &mut |lower| {
                    let own = lower.read(left)?;
                    let own = lower.convert(own, &left.kind, kind);
                    let other = lower.read(right)?;
                    lower.divisor(*operator, sort_of(kind), &own, &other, expr.place);
                    let made = lower.binary(*operator, sort_of(kind), &own, &other);
                    Ok(lower.convert(made, kind, &left.kind))
                })?;
                self.assign(left, &made)?;
                Ok(made)
            }
            Node::Choose(test, left, right) => {
                let (test, swap) = match &test.node {
                    Node::Unary(Unary::Not, own) => (self.read(own)?, true),
                    Node::Literal(_) | Node::Loose(_) | Node::Text | Node::Null | Node::Variable(_) | Node::Member(..) | Node::Index(..) | Node::Mips(_) | Node::Level(..) | Node::Pick(..) | Node::Unary(..) | Node::Step { .. } | Node::Binary(..) | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Convert(_) | Node::Build(_) | Node::Call(..) | Node::Send(..) | Node::Intrinsic(..) | Node::Method(..) => (self.read(test)?, false),
                };
                let (own, other) = (self.read(left)?, self.read(right)?);
                let (own, other) = if swap { (other, own) } else { (own, other) };
                Ok(self.build.each(Op::MOVC, &[&test, &own, &other]))
            }
            Node::Comma(left, right) => {
                self.eval(left)?;
                self.eval(right)
            }
            Node::Convert(own) => self.converted(own, &expr.kind, expr.place),
            Node::Build(all) => {
                let mut cells = Vec::new();
                for one in all {
                    cells.extend(self.eval(one)?);
                }
                Ok(cells)
            }
            Node::Call(number, all) => self.call(*number, None, all, expr.place),
            Node::Send(own, number, all) => self.call(*number, Some(own), all, expr.place),
            Node::Intrinsic(name, all) => self.intrinsic(name, all, expr),
            Node::Method(own, name, all) => self.method(own, name, all, expr),
        }
    }

    /// 構造体の値になる式 `own` の、`at` 番目の成員の値。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 構造体の値になる式 `own` の、`at` 番目の成員の値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr, usize) -> Result<Vec<Cell>, Stuck>)]
    fn membered(&mut self, own: &Expr, at: usize) -> Result<Vec<Cell>, Stuck> {
        let cells = self.eval(own)?;
        let (from, width) = member(&own.kind, at);
        Ok(Cell::part(&cells, from, width))
    }

    /// `exact` なら、`body` を書かれたとおりに計算する。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: `exact` なら、`body` を書かれたとおりに計算する @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, bool, &mut F) -> Result<T, Stuck>)]
    pub(super) fn exactly<T, F: FnMut(&mut Self) -> Result<T, Stuck>>(&mut self, exact: bool, body: &mut F) -> Result<T, Stuck> {
        let outer = self.build.exact;
        self.build.exact |= exact;
        let made = body(self);
        self.build.exact = outer;
        made
    }

    /// 割る数を確かめる。
    ///
    /// # 契約
    /// - 後: 割る数を確かめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Binary, Sort, &[Cell], &[Cell], Place) -> ())]
    fn divisor(&mut self, operator: Binary, sort: Sort, left: &[Cell], right: &[Cell], place: Place) {
        let what = match operator {
            Binary::Divide => "divides",
            Binary::Modulo => "modulus",
            Binary::Multiply | Binary::Add | Binary::Subtract | Binary::Left | Binary::Right | Binary::Less | Binary::More | Binary::AtMost | Binary::AtLeast | Binary::Same | Binary::Differ | Binary::And | Binary::Exclusive | Binary::Or | Binary::Both | Binary::Either => return,
        };
        let known = |cells: &[Cell]| cells.iter().all(|cell| cell.as_word().is_some());
        let zero = |cell: &Cell| cell.as_word().is_some_and(|value| value == 0 || (sort == Sort::Real && value == 0x8000_0000));
        let folded = known(left) && known(right);
        if sort != Sort::Real {
            let width = left.len().max(right.len());
            let zeros = (0..width).filter(|&at| right.get(at).or_else(|| right.first()).is_some_and(zero)).count();
            for _ in 0..zeros {
                self.wrong(place, "X4010", "Unsigned integer divide by zero".to_owned());
            }
            if sort == Sort::Int && !folded {
                self.warn(place, "X3556", format!("integer {what} may be much slower, try using uints if possible."));
            }
            return;
        }
        let width = left.len().max(right.len());
        let zeros = if right.len() == 1 { if right.iter().any(zero) { width } else { 0 } } else { right.iter().filter(|cell| zero(cell)).count() };
        let once: usize = if self.target.major >= 5 { 5 } else { 3 };
        let each = if folded || (operator == Binary::Modulo && zeros == width) {
            1
        } else if operator == Binary::Modulo {
            once.saturating_mul(2)
        } else {
            once
        };
        self.zeroed(zeros.saturating_mul(each), place);
    }

    /// 0 で割った警告を `count` 個書く。
    ///
    /// # 契約
    /// - 後: 0 で割った警告を `count` 個書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, usize, Place) -> ())]
    pub(super) fn zeroed(&mut self, count: usize, place: Place) {
        for _ in 0..count {
            self.notes.push(Note { wrong: false, ..Note::wrong(place, "X4008", "floating point division by zero".to_owned()) });
        }
    }

    /// 式 `expr` の指す置き場から読んだ値。値しか無い式なら無い。
    ///
    /// どの成分も決まっていない並びを、決まっていない番号で読むなら、並びをレジスタに置かない。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`。値しか無い式なら `Ok(None)`
    /// - 後: 式 `expr` の指す置き場から読んだ値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr) -> Result<Option<Vec<Cell>>, Stuck>)]
    fn placed(&mut self, expr: &Expr) -> Result<Option<Vec<Cell>>, Stuck> {
        let cells = match self.spot(expr) {
            Err(Stuck::Array(number)) if self.barren(number) => self.unset(Some(number), &expr.kind),
            spot => match spot? {
                Some(spot) => self.load(&spot),
                None => return Ok(None),
            },
        };
        Ok(Some(self.sourced(expr, cells)))
    }

    /// 置き場のある式の値。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 置き場のある式の値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr) -> Result<Vec<Cell>, Stuck>)]
    fn spotted(&mut self, expr: &Expr) -> Result<Vec<Cell>, Stuck> {
        self.placed(expr)?.ok_or(Stuck::Wrong)
    }

    /// 添え字の式の値。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 添え字の式の値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr, &Expr, &Expr) -> Result<Vec<Cell>, Stuck>)]
    fn indexed(&mut self, expr: &Expr, own: &Expr, at: &Expr) -> Result<Vec<Cell>, Stuck> {
        if own.kind.as_object().is_some() {
            return self.element(expr, own, at);
        }
        if let Some(cells) = self.placed(expr)? {
            return Ok(cells);
        }
        let cells = self.eval(own)?;
        let index = Cell::at(&self.read(at)?, 0);
        let width = layout::count(&expr.kind);
        if let Some(value) = index.as_word() {
            self.bounded(own, value, expr.place)?;
            let from = host_len(value).saturating_mul(width);
            return Ok(Cell::part(&cells, from, width));
        }
        let outer = core::mem::replace(&mut self.current, expr.place);
        let cells = self.used(cells);
        self.current = outer;
        let real = layout::leaves(&expr.kind).iter().all(|leaf| leaf.is_some_and(|scalar| crate::lower::convert::sort(scalar) == Sort::Real));
        Ok(self.selected(&cells, width, index, real))
    }

    /// 添え字 `value` が、並び `own` の中か。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 添え字 `value` が、並び `own` の中か @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr, u32, Place) -> Result<(), Stuck>)]
    pub(super) fn bounded(&mut self, own: &Expr, value: u32, place: Place) -> Result<(), Stuck> {
        let count = match own.kind.as_array() {
            Some((_, count)) => count,
            None => own.kind.as_number().map(|number| match number.shape {
                Shape::One => 1,
                Shape::Vector(count) | Shape::Matrix(count, _) => u32::from(count),
            }).absent(Absent::Omitted, 0),
        };
        if value < count {
            return Ok(());
        }
        let opened = self.frames.iter().any(|frame| matches!(frame, crate::lower::Frame::Open(..)));
        let text = if opened { BEYOND } else { "array index out of bounds" };
        Err(self.wrong(place, "X3504", text.to_owned()))
    }

    /// 式 `target` の置き場に `cells` を書く。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 式 `target` の置き場に `cells` を書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr, &[Cell]) -> Result<(), Stuck>)]
    pub(super) fn assign(&mut self, target: &Expr, cells: &[Cell]) -> Result<(), Stuck> {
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Unary, &Expr) -> Result<Vec<Cell>, Stuck>)]
    fn unary(&mut self, operator: Unary, own: &Expr) -> Result<Vec<Cell>, Stuck> {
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
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, bool, bool, &Expr) -> Result<Vec<Cell>, Stuck>)]
    fn stepped(&mut self, grow: bool, after: bool, target: &Expr) -> Result<Vec<Cell>, Stuck> {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Binary, Sort, &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(super) fn binary(&mut self, operator: Binary, sort: Sort, left: &[Cell], right: &[Cell]) -> Vec<Cell> {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Sort, [Op; 3], &[Cell], &[Cell]) -> Vec<Cell>)]
    fn compared(&mut self, sort: Sort, ops: [Op; 3], left: &[Cell], right: &[Cell]) -> Vec<Cell> {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> [Vec<Cell>; 2])]
    pub(super) fn divided(&mut self, left: &[Cell], right: &[Cell]) -> [Vec<Cell>; 2] {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> Vec<Cell>)]
    fn distance(&mut self, cells: &[Cell]) -> Vec<Cell> {
        let minus: Vec<Cell> = cells.iter().map(|cell| cell.minus()).collect();
        self.build.each(Op::IMAX, &[&minus, cells])
    }

    /// 符号のある整数の商。
    ///
    /// # 契約
    /// - 後: 符号のある整数の商 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    fn quotient(&mut self, left: &[Cell], right: &[Cell]) -> Vec<Cell> {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    fn remainder(&mut self, left: &[Cell], right: &[Cell]) -> Vec<Cell> {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    fn modulo(&mut self, left: &[Cell], right: &[Cell]) -> Vec<Cell> {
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
