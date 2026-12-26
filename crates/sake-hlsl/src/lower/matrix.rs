//! 並びと行列の積・内積・行列式。

use sake_num::{Absent, OrAbsent as _};

use crate::kinds::{Shape, Type};
use crate::lower::code::{Cell, Op};
use crate::lower::convert::{Sort, sort_of};
use crate::lower::{Lower, Stuck};

/// 行と列に分けた成分。行が先。
type Grid = Vec<Vec<Cell>>;

/// 行と列を入れ替える。
///
/// # 契約
/// - 後: 行と列を入れ替える @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Vec<Cell>]) -> Grid)]
fn flipped(grid: &[Vec<Cell>]) -> Grid {
    let width = grid.first().map(Vec::len).absent(Absent::Empty, 0);
    (0..width).map(|at| grid.iter().filter_map(|row| row.get(at)).copied().collect()).collect()
}

/// どの行も1つのレジスタから読めるか。
///
/// # 契約
/// - 後: どの行も1つのレジスタから読めるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Vec<Cell>]) -> bool)]
fn lined(grid: &[Vec<Cell>]) -> bool {
    grid.iter().all(|row| row.first().is_none_or(|first| row.iter().all(|cell| first.mates(*cell))))
}

/// 型 `kind` の成分を行と列に分ける。
///
/// # 契約
/// - 後: 型 `kind` の成分を行と列に分ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Type, &[Cell]) -> Grid)]
fn grid(kind: &Type, cells: &[Cell]) -> Grid {
    let width = match kind.as_number().map(|number| number.shape) {
        Some(Shape::Matrix(_, columns)) => usize::from(columns),
        Some(Shape::One | Shape::Vector(_)) | None => cells.len(),
    };
    cells.chunks(width.max(1)).map(<[Cell]>::to_vec).collect()
}

/// 並び `cells` の、番号 `at` の成分。
///
/// # 契約
/// - 後: 並び `cells` の、番号 `at` の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Cell], &[usize]) -> Vec<Cell>)]
fn pick(cells: &[Cell], at: &[usize]) -> Vec<Cell> {
    at.iter().filter_map(|&at| cells.get(at)).copied().collect()
}

impl Lower<'_> {
    /// 内積。
    ///
    /// # 契約
    /// - 後: 成分の数に合う内積の命令の答えの一つの成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Sort, &[Cell], &[Cell]) -> Cell)]
    pub(super) fn dot(&mut self, sort: Sort, left: &[Cell], right: &[Cell]) -> Cell {
        let made = if sort == Sort::Real {
            self.build.inner(left, right)
        } else {
            let (low, high) = (left.get(..2).absent(Absent::PastEnd, left), left.get(2..).absent(Absent::PastEnd, &[]));
            let first = self.build.each(Op::IMUL, &[low, right.get(..2).absent(Absent::PastEnd, right)]);
            let mut sum = vec![self.folded(Op::IADD, &first)];
            for (&own, &other) in high.iter().zip(right.iter().skip(2)) {
                sum = self.build.each(Op::IMAD, &[&[own], &[other], &sum]);
            }
            sum
        };
        Cell::at(&made, 0)
    }

    /// 並び `line` で、行 `rows` を重ねた和。`behind` なら並びを右に置く。
    ///
    /// # 契約
    /// - 後: 並び `line` で、行 `rows` を重ねた和。`behind` なら並びを右に置く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Sort, &[Cell], &[Vec<Cell>], bool) -> Vec<Cell>)]
    fn blended(&mut self, sort: Sort, line: &[Cell], rows: &[Vec<Cell>], behind: bool) -> Vec<Cell> {
        let (times, plus) = if sort == Sort::Real { (Op::MUL, Op::MAD) } else { (Op::IMUL, Op::IMAD) };
        let order: &[usize] = if rows.len() > 1 { &[1, 0, 2, 3] } else { &[0] };
        let mut sum: Option<Vec<Cell>> = None;
        for &at in order {
            let (Some(&own), Some(row)) = (line.get(at), rows.get(at)) else { continue };
            sum = Some(match sum {
                None => self.build.each(times, &[&[own], row]),
                Some(sum) if behind => self.build.each(plus, &[row, &[own], &sum]),
                Some(sum) => self.build.each(plus, &[&[own], row, &sum]),
            });
        }
        sum.absent_default(Absent::Omitted)
    }

    /// 横の並びと行列の積。`behind` なら並びを右に置く。
    ///
    /// # 契約
    /// - 後: 横の並びと行列の積。`behind` なら並びを右に置く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Sort, &[Cell], &Grid, bool) -> Vec<Cell>)]
    fn across(&mut self, sort: Sort, line: &[Cell], grid: &Grid, behind: bool) -> Vec<Cell> {
        let columns = flipped(grid);
        if lined(&columns) || !lined(grid) {
            columns.iter().map(|column| if behind { self.dot(sort, column, line) } else { self.dot(sort, line, column) }).collect()
        } else {
            self.blended(sort, line, grid, behind)
        }
    }

    /// 行列と縦の並びの積。
    ///
    /// # 契約
    /// - 後: 行列と縦の並びの積 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Sort, &Grid, &[Cell]) -> Vec<Cell>)]
    fn down(&mut self, sort: Sort, grid: &Grid, line: &[Cell]) -> Vec<Cell> {
        self.across(sort, line, &flipped(grid), true)
    }

    /// `mul`
    ///
    /// # 契約
    /// - 後: 行と列の内積か、列の倍の和で作った積の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, [&Type; 2], &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(super) fn product(&mut self, kinds: [&Type; 2], left: &[Cell], right: &[Cell]) -> Vec<Cell> {
        let [own, other] = kinds;
        let sort = sort_of(own);
        let shape = |kind: &Type| kind.as_number().map(|number| number.shape).absent(Absent::Omitted, Shape::One);
        let real = sort == Sort::Real;
        match (shape(own), shape(other)) {
            (Shape::One, _) | (_, Shape::One) => self.build.each(if real { Op::MUL } else { Op::IMUL }, &[left, right]),
            (Shape::Vector(_), Shape::Vector(_)) => vec![self.dot(sort, left, right)],
            (Shape::Vector(_), Shape::Matrix(..)) => self.across(sort, left, &grid(other, right), false),
            (Shape::Matrix(..), Shape::Vector(_)) => self.down(sort, &grid(own, left), right),
            (Shape::Matrix(..), Shape::Matrix(..)) => {
                let (first, second) = (grid(own, left), grid(other, right));
                let columns = flipped(&second);
                if !lined(&first) {
                    let made: Grid = columns.iter().map(|column| self.down(sort, &first, column)).collect();
                    return flipped(&made).concat();
                }
                first.iter().flat_map(|row| self.across(sort, row, &second, false)).collect()
            }
        }
    }

    /// `transpose`
    ///
    /// # 契約
    /// - 後: 行と列を入れ替えた成分の並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Type, &[Cell]) -> Vec<Cell>)]
    pub(super) fn transposed(kind: &Type, cells: &[Cell]) -> Vec<Cell> {
        flipped(&grid(kind, cells)).concat()
    }

    /// 外積。
    ///
    /// # 契約
    /// - 後: 三つの成分の外積の命令の答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(super) fn cross(&mut self, left: &[Cell], right: &[Cell]) -> Vec<Cell> {
        let (forth, back) = ([1, 2, 0], [2, 0, 1]);
        let less = self.build.each(Op::MUL, &[&pick(left, &back), &pick(right, &forth)]);
        let less: Vec<Cell> = less.into_iter().map(Cell::negate).collect();
        self.build.each(Op::MAD, &[&pick(left, &forth), &pick(right, &back), &less])
    }

    /// `determinant`
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 2・3・4 次の行列式の命令の答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Type, &[Cell]) -> Result<Vec<Cell>, Stuck>)]
    pub(super) fn determinant(&mut self, kind: &Type, cells: &[Cell]) -> Result<Vec<Cell>, Stuck> {
        let rows = grid(kind, cells);
        match rows.as_slice() {
            [row] => Ok(row.clone()),
            [first, second] => {
                let less = self.build.each(Op::MUL, &[&pick(second, &[0]), &pick(first, &[1])]);
                let less: Vec<Cell> = less.into_iter().map(Cell::negate).collect();
                Ok(self.build.each(Op::MAD, &[&pick(first, &[0]), &pick(second, &[1]), &less]))
            }
            [first, second, third] => {
                let made = self.cross(second, third);
                Ok(vec![self.dot(Sort::Real, &made, first)])
            }
            [first, second, third, last] => {
                let orders = [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]];
                let mut parts = Vec::new();
                for order in &orders {
                    let made = self.cross(&pick(third, order), &pick(last, order));
                    parts.push(self.dot(Sort::Real, &made, &pick(second, order)));
                }
                Ok(vec![self.dot(Sort::Real, &parts, first)])
            }
            _ => Err(Stuck::Wrong),
        }
    }
}
