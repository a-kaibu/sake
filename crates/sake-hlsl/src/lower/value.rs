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
use crate::lower::flush::{folded_value, operands};
use crate::lower::{Lower, Note, Stuck};
mod arithmetic;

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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Expr) -> Result<Vec<Cell>, Stuck>)]
    pub(super) fn eval(&mut self, expr: &Expr) -> Result<Vec<Cell>, Stuck> {
        let recast = matches!(expr.node, Node::Intrinsic("asint" | "asuint" | "asfloat", ..));
        let counts = !recast && matches!(expr.node, Node::Unary(..) | Node::Binary(..) | Node::Intrinsic(..));
        if !counts && !recast && !matches!(expr.node, Node::Step { .. } | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Call(..) | Node::Send(..) | Node::Method(..)) {
            let made = self.valued(expr)?;
            let gathered = matches!(expr.node, Node::Build(_) | Node::Pick(..) | Node::Convert(_));
            return Ok(if gathered && sort_of(&expr.kind) == Sort::Real { folded_value(made) } else { made });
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Expr) -> Result<Vec<Cell>, Stuck>)]
    fn valued(&mut self, expr: &Expr) -> Result<Vec<Cell>, Stuck> {
        match &expr.node {
            Node::Literal(value) | Node::Loose(value) => {
                let own = word(super::super::fold::cast(*value, expr.kind.as_number().ok_or(Stuck::Wrong)?.scalar));
                let own = vec![own; layout::count(&expr.kind)];
                Ok(if sort_of(&expr.kind) == Sort::Real { operands(own) } else { own })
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
                let scales = sort == Sort::Real && matches!(operator, Binary::Multiply | Binary::Divide);
                let (own, other) = if scales { (operands(own), operands(other)) } else { (own, other) };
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Expr) -> Result<Vec<Cell>, Stuck>)]
    fn spotted(&mut self, expr: &Expr) -> Result<Vec<Cell>, Stuck> {
        self.placed(expr)?.ok_or(Stuck::Wrong)
    }

    /// 添え字の式の値。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 添え字の式の値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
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
}
