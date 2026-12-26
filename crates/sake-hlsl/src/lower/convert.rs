//! 型の変換。

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::Place;
use crate::kinds::{Kind, Scalar, Shape, Type};
use crate::tree::{Expr, Node, Unary, Value};
use crate::lower::code::{Base, Cell, Op};
use crate::lower::layout;
use crate::lower::{Lower, Stuck};

/// 計算の仕方で分けた元の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sort {
    /// bool。0 でなければ真。
    Bool,
    /// 符号のある整数。
    Int,
    /// 符号の無い整数。
    Uint,
    /// 小数。
    Real,
}

/// 元の型の計算の仕方。
///
/// # 契約
/// - 後: 元の型の計算の仕方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Scalar) -> Sort)]
pub(super) const fn sort(scalar: Scalar) -> Sort {
    match scalar {
        Scalar::Bool => Sort::Bool,
        Scalar::Int | Scalar::Min16Int | Scalar::Min12Int => Sort::Int,
        Scalar::Uint | Scalar::Min16Uint => Sort::Uint,
        Scalar::Half | Scalar::Float | Scalar::Double | Scalar::Min16Float | Scalar::Min10Float => Sort::Real,
    }
}

/// 数の型の計算の仕方。数でなければ小数とみなす。
///
/// # 契約
/// - 後: 数の型の計算の仕方。数でなければ小数とみなす @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Type) -> Sort)]
pub(super) fn sort_of(kind: &Type) -> Sort {
    kind.as_number().map(|number| sort(number.scalar)).absent(Absent::Omitted, Sort::Real)
}

/// 書かれた値の成分。
///
/// # 契約
/// - 後: 書かれた値の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Value) -> Cell)]
pub(super) fn word(value: Value) -> Cell {
    Cell::word(match value {
        Value::Bool(own) => {
            if own {
                u32::MAX
            } else {
                0
            }
        }
        Value::Int(own) => own.cast_unsigned(),
        Value::Uint(own) => own,
        Value::Real(own) => sake_raster::single::narrow(own).to_bits(),
    })
}

/// 1.0 のビット。
const ONE: Cell = Cell::real(1.0);
/// 0 のビット。
const ZERO: Cell = Cell::word(0);

impl Lower<'_> {
    /// 0 か全部 1 のどちらかにした真偽。
    ///
    /// # 契約
    /// - 後: 0 か全部 1 のどちらかにした真偽 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> Vec<Cell>)]
    pub(super) fn logic(&mut self, cells: &[Cell]) -> Vec<Cell> {
        if cells.iter().all(|&cell| self.build.masked(cell)) {
            return cells.to_vec();
        }
        self.build.each(Op::INE, &[cells, &[ZERO]])
    }

    /// 真偽を、真なら `yes`、偽なら 0 にする。
    ///
    /// # 契約
    /// - 後: 真偽を、真なら `yes`、偽なら 0 にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], Cell) -> Vec<Cell>)]
    fn weighed(&mut self, cells: &[Cell], yes: Cell) -> Vec<Cell> {
        self.build.each(Op::MOVC, &[cells, &[yes], &[ZERO]])
    }

    /// 整数を命令 `op` で小数にする。選んだ値に書かれた数があれば、選ぶ前に変える。
    ///
    /// # 契約
    /// - 後: 整数を命令 `op` で小数にする。選んだ値に書かれた数があれば、選ぶ前に変える @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, &[Cell]) -> Vec<Cell>)]
    fn reals(&mut self, op: Op, cells: &[Cell]) -> Vec<Cell> {
        let origins: Option<Vec<(Op, Vec<Cell>)>> = cells.iter().map(|&cell| self.build.origin(cell)).collect();
        if let Some(origins) = origins {
            let column = |at: usize| -> Vec<Cell> { origins.iter().filter_map(|own| own.1.get(at)).copied().collect() };
            let all = |wanted: Op| origins.iter().all(|own| own.0 == wanted);
            if all(Op::FTOI) && op == Op::ITOF {
                return self.build.each(Op::ROUND_Z, &[&column(0)]);
            }
            if all(Op::AND) && origins.iter().all(|own| own.1.first().is_some_and(|&cell| self.build.masked(cell)) && own.1.get(1).is_some_and(|cell| cell.as_word().is_some())) {
                let yes = self.build.each(op, &[&column(1)]);
                return self.build.each(Op::AND, &[&column(0), &yes]);
            }
            if all(Op::MOVC) && origins.iter().all(|own| own.1.iter().skip(1).any(|cell| cell.as_word().is_some())) {
                let (yes, no) = (self.build.each(op, &[&column(1)]), self.build.each(op, &[&column(2)]));
                return self.build.each(Op::MOVC, &[&column(0), &yes, &no]);
            }
        }
        self.build.each(op, &[cells])
    }

    /// 元の型を変える。
    ///
    /// # 契約
    /// - 後: 元の型を変える @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], Sort, Sort) -> Vec<Cell>)]
    pub(super) fn cast(&mut self, cells: &[Cell], from: Sort, to: Sort) -> Vec<Cell> {
        let known: Vec<Cell> = cells.iter().copied().filter(|cell| !cell.vacant()).collect();
        let mut made = self.turned(&known, from, to).into_iter();
        cells.iter().map(|&cell| if cell.vacant() { cell } else { made.next().absent(Absent::PastEnd, Cell::new(Base::Lost)) }).collect()
    }

    /// 決まっている値 `cells` を型 `from` から型 `to` にする。
    ///
    /// # 契約
    /// - 後: 決まっている値 `cells` を型 `from` から型 `to` にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], Sort, Sort) -> Vec<Cell>)]
    fn turned(&mut self, cells: &[Cell], from: Sort, to: Sort) -> Vec<Cell> {
        match (from, to) {
            (Sort::Int | Sort::Uint, Sort::Int | Sort::Uint | Sort::Bool) | (Sort::Bool, Sort::Bool) | (Sort::Real, Sort::Real) => {
                cells.to_vec()
            }
            (Sort::Real, Sort::Int) => self.build.each(Op::FTOI, &[cells]),
            (Sort::Real, Sort::Uint) => self.build.each(Op::FTOU, &[cells]),
            (Sort::Real, Sort::Bool) => self.build.each(Op::NE, &[&[ZERO], cells]),
            (Sort::Int, Sort::Real) => self.reals(Op::ITOF, cells),
            (Sort::Uint, Sort::Real) => self.reals(Op::UTOF, cells),
            (Sort::Bool, Sort::Real) => self.weighed(cells, ONE),
            (Sort::Bool, Sort::Int | Sort::Uint) => self.weighed(cells, Cell::word(1)),
        }
    }

    /// 型 `from` の値を型 `to` にする。
    ///
    /// # 契約
    /// - 後: 型 `from` の値を型 `to` にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Vec<Cell>, &Type, &Type) -> Vec<Cell>)]
    pub(super) fn convert(&mut self, cells: Vec<Cell>, from: &Type, to: &Type) -> Vec<Cell> {
        let cells = reshaped(cells, from, to);
        let own = layout::leaves(from);
        let wanted = layout::leaves(to);
        let single = own.len() == 1;
        let source = |at: usize| own.get(if single { 0 } else { at }).copied().flatten().map(sort);
        let mapped = numeric(from).zip(numeric(to)).is_some();
        let pairs: Vec<Option<(Sort, Sort)>> = wanted
            .iter()
            .enumerate()
            .map(|(at, &scalar)| {
                let from = if mapped { source(0) } else { source(at) };
                from.zip(scalar.map(sort))
            })
            .collect();
        self.recast(&cells, &pairs)
    }

    /// 成分ごとに、元の型 (前の型と後の型) を変える。
    ///
    /// # 契約
    /// - 後: 成分ごとに、元の型 (前の型と後の型) を変える @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Option<(Sort, Sort)>]) -> Vec<Cell>)]
    pub(super) fn recast(&mut self, cells: &[Cell], pairs: &[Option<(Sort, Sort)>]) -> Vec<Cell> {
        let mut made = Vec::new();
        let (mut cells, mut pairs) = (cells, pairs);
        while let Some(&first) = pairs.first() {
            let count = pairs.iter().take_while(|pair| **pair == first).count();
            let (part, rest) = cells.split_at(count.min(cells.len()));
            match first {
                Some((from, to)) => made.extend(self.cast(part, from, to)),
                None => made.extend_from_slice(part),
            }
            (cells, pairs) = (rest, pairs.get(count..).absent(Absent::PastEnd, &[]));
        }
        made
    }

    /// 型の変換の式。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 型の変換の式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr, &Type, Place) -> Result<Vec<Cell>, Stuck>)]
    pub(super) fn converted(&mut self, inner: &Expr, to: &Type, place: Place) -> Result<Vec<Cell>, Stuck> {
        let real = sort_of(to) == Sort::Real && to.as_number().is_some();
        if real && sort_of(&inner.kind) == Sort::Bool && let Node::Unary(Unary::Not, own) = &inner.node {
            let outer = core::mem::replace(&mut self.current, inner.place);
            let cells = self.read(own)?;
            self.current = outer;
            let made = self.build.each(Op::MOVC, &[&cells, &[ZERO], &[ONE]]);
            return Ok(reshaped(made, &inner.kind, to));
        }
        if real
            && sort_of(&inner.kind) == Sort::Int
            && !self.build.exact
            && let Node::Convert(own) = &inner.node
            && own.kind.as_number().is_some_and(|number| sort(number.scalar) == Sort::Real)
        {
            let cells = self.eval(own)?;
            let whole = inner.kind.as_number().is_some_and(|number| sort(number.scalar) == Sort::Uint);
            self.exceeded(&cells, !whole, inner.place);
            let cells = reshaped(reshaped(cells, &own.kind, &inner.kind), &inner.kind, to);
            if cells.iter().all(|cell| cell.as_word().is_some()) {
                let whole = self.build.each(Op::FTOI, &[&cells]);
                return Ok(self.build.each(Op::ITOF, &[&whole]));
            }
            return Ok(self.build.each(Op::ROUND_Z, &[&cells]));
        }
        if real && counted(inner) {
            let cells = self.build.fetch(Op::SAMPLE_INFO, 1, &[], crate::lower::code::Fetch::default());
            return Ok(reshaped(cells, &inner.kind, to));
        }
        let cells = self.eval(inner)?;
        if sort_of(&inner.kind) == Sort::Real && matches!(sort_of(to), Sort::Int | Sort::Uint) && inner.kind.as_number().is_some() {
            self.exceeded(&cells, sort_of(to) == Sort::Int, place);
        }
        Ok(self.convert(cells, &inner.kind, to))
    }
}

/// 描く先の標本の数そのままの式か。
///
/// # 契約
/// - 後: 描く先の標本の数そのままの式なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Expr) -> bool)]
fn counted(expr: &Expr) -> bool {
    match &expr.node {
        Node::Intrinsic("GetRenderTargetSampleCount", _) => true,
        Node::Intrinsic("asuint", all) => all.iter().all(counted),
        Node::Literal(_) | Node::Loose(_) | Node::Text | Node::Null | Node::Variable(_) | Node::Member(..) | Node::Index(..) | Node::Mips(_) | Node::Level(..) | Node::Pick(..) | Node::Unary(..) | Node::Step { .. } | Node::Binary(..) | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Convert(_) | Node::Build(_) | Node::Call(..) | Node::Send(..) | Node::Intrinsic(..) | Node::Method(..) => false,
    }
}

/// 数の並び方。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 数の並び方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Type) -> Option<Shape>)]
const fn numeric(kind: &Type) -> Option<Shape> {
    match kind.kind {
        Kind::Number(number) => Some(number.shape),
        Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) | Kind::Struct(_) | Kind::Array(..) => None,
    }
}

/// 成分の数を合わせる。1つの数は全部の成分に配り、多ければ左上だけを残す。
///
/// # 契約
/// - 後: 成分の数を合わせる。1つの数は全部の成分に配り、多ければ左上だけを残す @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Vec<Cell>, &Type, &Type) -> Vec<Cell>)]
fn reshaped(cells: Vec<Cell>, from: &Type, to: &Type) -> Vec<Cell> {
    let wanted = layout::count(to);
    if cells.len() == 1 {
        return cells.iter().cycle().take(wanted).copied().collect();
    }
    if let (Some(Shape::Matrix(_, own)), Some(Shape::Matrix(rows, columns))) = (numeric(from), numeric(to)) {
        let place = |row: u8, column: u8| usize::from(row.saturating_mul(own).saturating_add(column));
        return (0..rows).flat_map(|row| (0..columns).map(move |column| (row, column))).filter_map(|(row, column)| cells.get(place(row, column)).copied()).collect();
    }
    cells.into_iter().take(wanted).collect()
}
