//! 演算と呼び出しの値。

use sake_num::{Absent, OrAbsent as _};
use crate::algebra::{Operator, Sides};
use crate::kind::Kind;
use crate::tree::Expr;

use super::eval::{at_or, at_part, constant, gathered};
use super::run::Machine;
use super::value::{Cell, Known, Sources};

/// 列の順に並べた、列が `rows` 個の成分の行列の、`column` 列 `row` 行の成分。
fn at(cells: &[Cell], rows: usize, column: usize, row: usize) -> Cell {
    at_or(cells, column.saturating_mul(rows).saturating_add(row))
}

/// 行列の (列の数、行の数)。
fn shaped(kind: Kind) -> Option<(usize, usize)> {
    kind.shape().map(|(columns, rows)| (usize::from(columns), usize::from(rows)))
}

/// (列の数、行の数) の行列の成分を、列の順に `cell` で作る。
fn grid((columns, rows): (usize, usize), cell: impl Fn(usize, usize) -> Cell) -> Vec<Cell> {
    let mut out = Vec::new();
    for column in 0..columns {
        for row in 0..rows {
            out.push(cell(column, row));
        }
    }
    out
}

impl Machine<'_> {
    /// 積の和。
    pub(super) fn inner(&mut self, pairs: impl Iterator<Item = (Cell, Cell)>) -> Cell {
        let mut sum = Cell::constant(Known::Float(0.0));
        for (left, right) in pairs {
            let product = left.times(&right, &mut self.doubt);
            sum = sum.combined(&product, |one, two| Some(Known::Float(one.float()? + two.float()?)));
        }
        sum
    }

    /// 線形代数の積。
    fn linear(&mut self, sides: Sides, left: &[Cell], right: &[Cell]) -> Vec<Cell> {
        let mut out = Vec::new();
        match (shaped(sides.left), shaped(sides.right)) {
            (Some((columns, rows)), None) => {
                for row in 0..rows {
                    let pairs: Vec<(Cell, Cell)> = (0..columns).map(|column| (at(left, rows, column, row), at(right, 1, column, 0))).collect();
                    out.push(self.inner(pairs.into_iter()));
                }
            }
            (None, Some((columns, rows))) => {
                for column in 0..columns {
                    let pairs: Vec<(Cell, Cell)> = (0..rows).map(|row| (at(left, 1, row, 0), at(right, rows, column, row))).collect();
                    out.push(self.inner(pairs.into_iter()));
                }
            }
            (Some((columns, rows)), Some((across, down))) => {
                for column in 0..across {
                    for row in 0..rows {
                        let pairs: Vec<(Cell, Cell)> = (0..columns).map(|step| (at(left, rows, step, row), at(right, down, column, step))).collect();
                        out.push(self.inner(pairs.into_iter()));
                    }
                }
            }
            (None, None) => self.doubt = true,
        }
        out
    }

    /// 二つの値の演算。
    pub(super) fn binary(&mut self, operator: Operator, left: &Expr, right: &Expr) -> Vec<Cell> {
        let sides = Sides { left: left.kind, right: right.kind };
        let one = self.value(left);
        let two = self.value(right);
        // 同じ式同士の差や比較は、翻訳器が値を読まずに決めることがある。
        let cancels = !matches!(operator, Operator::Add | Operator::Multiply | Operator::And | Operator::Or);
        if cancels && left == right && !gathered(&one).is_empty() {
            self.doubt = true;
        }
        if operator.linear(sides) {
            return self.linear(sides, &one, &two);
        }
        let width = one.len().max(two.len());
        let spread = |cells: &[Cell], at: usize| at_or(cells, if cells.len() == 1 { 0 } else { at });
        let mut out = Vec::new();
        for at in 0..width {
            let (first, second) = (spread(&one, at), spread(&two, at));
            out.push(self.pair(operator, first, &second));
        }
        // ベクトルと行列の `==` と `!=` は、一つの `bool`。
        if matches!(operator, Operator::Equal | Operator::NotEqual) && width > 1 {
            let mut all = Cell { known: if constant(&out) { Some(Known::Opaque) } else { None }, sources: Sources::new() };
            all.absorb(&gathered(&out));
            return vec![all];
        }
        out
    }

    /// 成分一つずつの演算。
    fn pair(&mut self, operator: Operator, left: Cell, right: &Cell) -> Cell {
        let either = |cell: &Cell, value: bool| cell.known == Some(Known::Bool(value));
        match operator {
            Operator::Multiply => left.times(right, &mut self.doubt),
            Operator::And if either(&left, false) || either(right, false) => Cell::constant(Known::Bool(false)),
            Operator::Or if either(&left, true) || either(right, true) => Cell::constant(Known::Bool(true)),
            Operator::Add
            | Operator::Subtract
            | Operator::Divide
            | Operator::Less
            | Operator::Greater
            | Operator::LessEqual
            | Operator::GreaterEqual
            | Operator::Equal
            | Operator::NotEqual
            | Operator::And
            | Operator::Or
            | Operator::Xor => left.combined(right, |one, two| folded(operator, one, two)),
        }
    }

    /// 組み込み関数と、翻訳の足す関数の呼び出し。
    pub(super) fn call(&mut self, name: &str, kind: Kind, parts: &[Expr]) -> Vec<Cell> {
        let values: Vec<Vec<Cell>> = parts.iter().map(|part| self.value(part)).collect();
        let width = usize::from(kind.components());
        let first = values.first().cloned().absent(Absent::Empty, Vec::new());
        if let (Some(to), true) = (shaped(kind), name.starts_with("glsl_diagonal_")) {
            return grid(to, |column, row| if column == row { at_or(&first, 0) } else { Cell::constant(Known::Float(0.0)) });
        }
        if let (Some(to), Some((columns, rows))) = (shaped(kind), parts.first().and_then(|part| shaped(part.kind)).filter(|_| name.starts_with("glsl_resized_"))) {
            return grid(to, |column, row| if column < columns && row < rows { at(&first, rows, column, row) } else { Cell::constant(Known::Float(if column == row { 1.0 } else { 0.0 })) });
        }
        // 列・転置・直積は、成分の場所が同じでない。
        let shape = |at: usize| parts.get(at).and_then(|part| shaped(part.kind));
        if let (Some((_, rows)), Some(at)) = (shape(0), name.strip_prefix("glsl_column_").and_then(|rest| rest.rsplit_once('_')).and_then(|(_, at)| at.parse::<usize>().ok())) {
            return (0..rows).map(|row| at_or(&first, at.saturating_mul(rows).saturating_add(row))).collect();
        }
        if let (Some(to), Some((_, rows)), true) = (shaped(kind), shape(0), name == "transpose") {
            return grid(to, |column, row| at(&first, rows, row, column));
        }
        if let (Some(to), true) = (shaped(kind), name.starts_with("glsl_outer_")) {
            let across = at_part(&values, 1);
            return grid(to, |column, row| {
                let mut cell = at_or(&first, row);
                cell.absorb(&at_or(&across, column).sources);
                cell.known = cell.known.filter(|_| at_or(&across, column).known.is_some()).map(|_| Known::Opaque);
                cell
            });
        }
        // 定数の重みや指数は、翻訳器が他の引数を落とすことがある。
        let decides = |at: usize| values.get(at).is_some_and(|cells| cells.iter().any(|cell| cell.known.is_some()));
        let read = values.iter().any(|cells| !gathered(cells).is_empty());
        if read && ((name == "lerp" && decides(2)) || (name == "pow" && decides(1))) {
            self.doubt = true;
        }
        match name {
            "dot" => {
                let second = at_part(&values, 1);
                vec![self.inner(first.into_iter().zip(second))]
            }
            "length" | "distance" | "normalize" | "cross" | "reflect" | "refract" | "faceforward" | "any" | "all" => {
                let mut every = Cell { known: if values.iter().all(|cells| constant(cells)) { Some(Known::Opaque) } else { None }, sources: Sources::new() };
                for cells in &values {
                    every.absorb(&gathered(cells));
                }
                vec![every; width]
            }
            _ => (0..width)
                .map(|at| {
                    let mut known = true;
                    let mut sources = Sources::new();
                    for cells in &values {
                        let cell = at_or(cells, if cells.len() == 1 { 0 } else { at });
                        known &= cell.known.is_some();
                        sources.extend(cell.sources);
                    }
                    Cell { known: known.then_some(Known::Opaque), sources }
                })
                .collect(),
        }
    }
}

/// 定数同士の演算。
fn folded(operator: Operator, left: Known, right: Known) -> Option<Known> {
    if let (Known::Int(one), Known::Int(two)) = (left, right) {
        return Some(match operator {
            Operator::Add => Known::Int(one.checked_add(two)?),
            Operator::Subtract => Known::Int(one.checked_sub(two)?),
            Operator::Divide => Known::Int(one.checked_div(two)?),
            Operator::Less => Known::Bool(one < two),
            Operator::Greater => Known::Bool(one > two),
            Operator::LessEqual => Known::Bool(one <= two),
            Operator::GreaterEqual => Known::Bool(one >= two),
            Operator::Equal => Known::Bool(one == two),
            Operator::NotEqual => Known::Bool(one != two),
            Operator::Multiply | Operator::And | Operator::Or | Operator::Xor => return None,
        });
    }
    if let (Known::Bool(one), Known::Bool(two)) = (left, right) {
        return Some(match operator {
            Operator::And => Known::Bool(one && two),
            Operator::Or => Known::Bool(one || two),
            Operator::Xor | Operator::NotEqual => Known::Bool(one != two),
            Operator::Equal => Known::Bool(one == two),
            Operator::Add | Operator::Subtract | Operator::Multiply | Operator::Divide | Operator::Less | Operator::Greater | Operator::LessEqual | Operator::GreaterEqual => return None,
        });
    }
    let (one, two) = (left.float()?, right.float()?);
    Some(match operator {
        Operator::Add => Known::Float(one + two),
        Operator::Subtract => Known::Float(one - two),
        Operator::Divide => Known::Float(one / two),
        Operator::Less => Known::Bool(one < two),
        Operator::Greater => Known::Bool(one > two),
        Operator::LessEqual => Known::Bool(one <= two),
        Operator::GreaterEqual => Known::Bool(one >= two),
        Operator::Equal | Operator::NotEqual | Operator::Multiply | Operator::And | Operator::Or | Operator::Xor => return None,
    })
}
