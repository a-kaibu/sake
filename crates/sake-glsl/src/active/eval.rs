//! 式の値。成分ごとに、定数と出どころを求める。行列は列の順に成分を並べる。

use sake_num::{Absent, OrAbsent as _};
use crate::arrays::value as integer;
use crate::kind::Kind;
use crate::tree::{Expr, Node};

use super::run::Machine;
use super::value::{Cell, Known, Source, Sources};

/// 成分を全て `known` にした値。
fn filled(kind: Kind, known: Known) -> Vec<Cell> {
    vec![Cell::constant(known); usize::from(kind.components())]
}

/// 全ての成分の出どころ。
pub(super) fn gathered(cells: &[Cell]) -> Sources {
    let mut all = Sources::new();
    for cell in cells {
        for source in &cell.sources {
            all.insert(source.clone());
        }
    }
    all
}

/// 全ての成分が定数か。
pub(super) fn constant(cells: &[Cell]) -> bool {
    cells.iter().all(|cell| cell.known.is_some())
}

/// 数を `kind` の成分の型にする。
fn converted(cell: Cell, kind: Kind) -> Cell {
    let known = cell.known.map(|known| match (kind, known) {
        (Kind::Int, Known::Int(_)) | (Kind::Bool, Known::Bool(_)) => known,
        // 小数から整数への定数の変換は求めない。
        (Kind::Int, Known::Float(_) | Known::Bool(_) | Known::Opaque) => Known::Opaque,
        (Kind::Bool, Known::Int(_) | Known::Float(_) | Known::Opaque) => known.float().map(|value| Known::Bool(value != 0.0)).absent(Absent::Declined, Known::Opaque),
        (Kind::Float | Kind::Vec2 | Kind::Vec3 | Kind::Vec4 | Kind::Mat2 | Kind::Mat3 | Kind::Mat4 | Kind::Sampler2D, _) => known.float().map(Known::Float).absent(Absent::Declined, Known::Opaque),
    });
    Cell { known, sources: cell.sources }
}

/// 書かれた数。
fn literal(text: &[u8], kind: Kind) -> Known {
    let read = match kind {
        Kind::Bool => Some(Known::Bool(text == b"true")),
        Kind::Int => integer(text).and_then(|value| i32::try_from(value).ok()).map(Known::Int),
        Kind::Float | Kind::Vec2 | Kind::Vec3 | Kind::Vec4 | Kind::Mat2 | Kind::Mat3 | Kind::Mat4 | Kind::Sampler2D => {
            core::str::from_utf8(text).ok().and_then(|text| text.parse().ok()).map(Known::Float)
        }
    };
    // 読めない書き方の数は、値の分からない定数。
    read.absent(Absent::Declined, Known::Opaque)
}

/// `x` `y` `z` `w` の成分の番号。
pub(super) const fn lane(letter: char) -> usize {
    match letter {
        'y' => 1,
        'z' => 2,
        'w' => 3,
        _ => 0,
    }
}

impl Machine<'_> {
    /// 式の成分の値。
    pub(super) fn value(&mut self, expr: &Expr) -> Vec<Cell> {
        let kind = expr.kind;
        match &expr.node {
            Node::Literal(text) => filled(kind, literal(text, kind)),
            Node::Name(name) => self.named(name, kind),
            Node::Element(name, index) => {
                let index = self.value(index);
                self.element(name, kind, &at_or(&index, 0))
            }
            Node::Build(parts) => {
                let mut cells = Vec::new();
                for part in parts {
                    cells.extend(self.value(part));
                }
                let width = usize::from(kind.components());
                if cells.len() == 1 && width > 1 {
                    cells = vec![at_or(&cells, 0); width];
                }
                cells.truncate(width);
                cells.into_iter().map(|cell| converted(cell, kind)).collect()
            }
            Node::Columns(parts) => {
                let mut cells = Vec::new();
                for part in parts {
                    cells.extend(self.value(part));
                }
                cells.into_iter().map(|cell| converted(cell, Kind::Float)).collect()
            }
            Node::Componentwise(parts) => {
                let values: Vec<Vec<Cell>> = parts.iter().map(|part| self.value(part)).collect();
                let (one, two) = (at_part(&values, 0), at_part(&values, 1));
                one.into_iter().zip(two).map(|(left, right)| left.times(&right, &mut self.doubt)).collect()
            }
            Node::Call(name, parts) => self.call(name, kind, parts),
            Node::Pick(one, letters) => {
                let cells = self.value(one);
                letters.chars().map(|letter| at_or(&cells, lane(letter))).collect()
            }
            Node::Sample(name, place) => {
                let place = self.value(place);
                let mut texel = Cell::input(Source::Uniform(name.as_bytes().to_vec(), 0));
                texel.absorb(&gathered(&place));
                vec![texel; 4]
            }
            Node::Negate(one) => {
                let cells = self.value(one);
                cells.into_iter().map(|cell| {
                    let known = cell.known.map(|known| match known {
                        Known::Int(value) => value.checked_neg().map(Known::Int).absent(Absent::OutOfRange, Known::Opaque),
                        Known::Float(value) => Known::Float(-value),
                        Known::Bool(_) | Known::Opaque => Known::Opaque,
                    });
                    Cell { known, sources: cell.sources }
                }).collect()
            }
            Node::Not(one) => {
                let cells = self.value(one);
                cells.into_iter().map(|cell| {
                    let known = cell.known.map(|known| match known {
                        Known::Bool(value) => Known::Bool(!value),
                        Known::Int(_) | Known::Float(_) | Known::Opaque => Known::Opaque,
                    });
                    Cell { known, sources: cell.sources }
                }).collect()
            }
            Node::Select(condition, then, other) => {
                let condition = at_or(&self.value(condition), 0);
                match condition.known {
                    Some(Known::Bool(true)) => self.value(then),
                    Some(Known::Bool(false)) => self.value(other),
                    known => {
                        self.doubt |= known.is_some() || then == other;
                        let (one, two) = (self.value(then), self.value(other));
                        one.into_iter().zip(two).map(|(left, right)| {
                            let mut both = left.joined(&right);
                            both.absorb(&condition.sources);
                            both
                        }).collect()
                    }
                }
            }
            Node::Binary(operator, left, right) => self.binary(*operator, left, right),
            // 式の中の利用者の関数は、先に文にしてある。
            Node::Invoke(..) => {
                self.doubt = true;
                filled(kind, Known::Opaque)
            }
        }
    }
}

/// `at` 番の成分。無ければ値の分からない定数。
pub(super) fn at_or(cells: &[Cell], at: usize) -> Cell {
    cells.get(at).cloned().absent(Absent::PastEnd, Cell::constant(Known::Opaque))
}

/// `at` 番の引数の成分。
pub(super) fn at_part(values: &[Vec<Cell>], at: usize) -> Vec<Cell> {
    values.get(at).cloned().absent(Absent::PastEnd, Vec::new())
}

