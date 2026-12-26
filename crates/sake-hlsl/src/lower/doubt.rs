//! 組み込み関数の引数を見て書く警告。

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::Place;
use crate::lower::{Lower, Note};
use crate::lower::code::{Base, Cell, Op};
use crate::lower::convert::Sort;

/// 書かれた小数。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 書かれた小数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Cell) -> Option<f32>)]
fn known(cell: Cell) -> Option<f32> {
    cell.as_word().map(f32::from_bits)
}

impl Lower<'_> {
    /// 引数 `a` と `b` の組み込み関数 `name` の警告を書く。
    ///
    /// # 契約
    /// - 後: 引数 `a` と `b` の組み込み関数 `name` の警告を書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &str, Sort, &[Cell], &[Cell], Place) -> ())]
    pub(super) fn doubted(&mut self, name: &str, sort: Sort, a: &[Cell], b: &[Cell], place: Place) {
        let count = |test: fn(f32) -> bool| a.iter().filter(|&&cell| known(cell).is_some_and(test)).count();
        let any = |test: fn(f32) -> bool| a.iter().any(|&cell| known(cell).is_some_and(test));
        let imaginary = || "imaginary square root".to_owned();
        let indefinite = || "indefinite logarithm".to_owned();
        match name {
            "abs" if sort == Sort::Uint => {
                self.warn(place, "X3581", "abs on unsigned values is not meaningful, ignoring".to_owned());
            }
            "sqrt" => self.told(count(|own| own < 0.0), place, "X4118", imaginary()),
            "asin" | "acos" => self.told(count(|own| own.abs() > 1.0), place, "X4118", imaginary()),
            "log" | "log2" | "log10" => self.told(count(|own| own < 0.0), place, "X4119", indefinite()),
            "rcp" => self.zeroed(count(|own| own == 0.0), place),
            "rsqrt" => {
                self.told(count(|own| own < 0.0), place, "X4118", imaginary());
                self.zeroed(count(|own| own == 0.0), place);
            }
            "fmod" => {
                let width = a.len().max(b.len());
                let zeros = (0..width).filter(|&at| {
                    let own = |all: &[Cell]| all.get(at).or_else(|| all.first()).copied();
                    own(b).and_then(known) == Some(0.0) && own(a).and_then(known).is_none()
                });
                let zeros = zeros.count();
                let each = if zeros == width || self.target.major < 5 { 1 } else { 5 };
                self.zeroed(zeros.saturating_mul(each), place);
            }
            "pow" => {
                let fixed = b.iter().all(|&cell| known(cell).is_some());
                let plain = b.iter().all(|&cell| known(cell).is_some_and(|own| own.fract() == 0.0 || own.abs() == 0.5));
                if self.eager && !plain && !a.iter().all(|&cell| self.span(cell, 0)[0] >= 0.0) {
                    let text = "pow(f, e) will not work for negative f, use abs(f) or conditionally handle negative values if you expect them";
                    self.warn(place, "X3571", text.to_owned());
                }
                if any(|own| own < 0.0) {
                    if fixed && b.iter().all(|&cell| known(cell) == Some(0.5)) {
                        self.warn(place, "X4118", imaginary());
                    } else if !fixed {
                        self.warn(place, "X4119", indefinite());
                    }
                }
            }
            _ => {}
        }
    }

    /// 同じ警告を `count` 個書く。
    ///
    /// # 契約
    /// - 後: 同じ警告を `count` 個書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, usize, Place, &str, String) -> ())]
    fn told(&mut self, count: usize, place: Place, code: &'static str, text: String) {
        for _ in 0..count {
            self.notes.push(Note { wrong: false, ..Note::wrong(place, code, text.clone()) });
        }
    }

    /// 書かれた小数 `cells` を整数にする時の、範囲を越えた警告を書く。
    ///
    /// # 契約
    /// - 後: 書かれた小数 `cells` を整数にする時の、範囲を越えた警告を書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], bool, Place) -> ())]
    pub(super) fn exceeded(&mut self, cells: &[Cell], signed: bool, place: Place) {
        for value in cells.iter().filter_map(|&cell| known(cell)) {
            let (fits, what, code) = if signed {
                ((-2_147_483_648.0..2_147_483_648.0).contains(&value), "integer", "X4114")
            } else {
                ((0.0..4_294_967_296.0).contains(&value), "unsigned", "X4115")
            };
            if !fits {
                self.warn(place, code, format!("Literal floating-point value out of {what} range for conversion: {value:.6}"));
            }
        }
    }

    /// 値 `cell` の、分かる範囲。
    ///
    /// # 契約
    /// - 後: 値 `cell` の、分かる範囲 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Cell, usize) -> [f64; 2])]
    fn span(&self, cell: Cell, depth: usize) -> [f64; 2] {
        const ANY: [f64; 2] = [f64::NEG_INFINITY, f64::INFINITY];
        if let Some(own) = known(cell) {
            return [f64::from(own); 2];
        }
        if cell.negative {
            let [low, high] = self.span(Cell { negative: false, ..cell }, depth);
            return [-high, -low];
        }
        if cell.absolute {
            let [low, high] = self.span(Cell { absolute: false, ..cell }, depth);
            let least = if low <= 0.0 && high >= 0.0 { 0.0 } else { low.abs().min(high.abs()) };
            return [least, low.abs().max(high.abs())];
        }
        let Base::Lane(value, _) = cell.base else { return ANY };
        if depth > 16 {
            return ANY;
        }
        let own = self.build.origin(cell).map(|(op, own)| self.reached(op, &own, depth.saturating_add(1))).absent(Absent::NotFound, ANY);
        if self.build.limited(value) { own.map(|end| end.clamp(0.0, 1.0)) } else { own }
    }

    /// 命令 `op` の答えの、分かる範囲。
    ///
    /// # 契約
    /// - 後: 命令 `op` の答えの、分かる範囲 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Op, &[Cell], usize) -> [f64; 2])]
    fn reached(&self, op: Op, own: &[Cell], depth: usize) -> [f64; 2] {
        const ANY: [f64; 2] = [f64::NEG_INFINITY, f64::INFINITY];
        const MORE: [f64; 2] = [0.0, f64::INFINITY];
        let deep = |cell: &Cell| self.span(*cell, depth);
        match (op, own) {
            (Op::EXP | Op::SQRT | Op::UTOF, _) => MORE,
            (Op::FRC, _) => [0.0, 1.0],
            (Op::SINCOS, _) => [-1.0, 1.0],
            (Op::ROUND_NI, [one]) => deep(one).map(f64::floor),
            (Op::ROUND_PI, [one]) => deep(one).map(f64::ceil),
            (Op::ROUND_NE | Op::ROUND_Z, [one]) => deep(one).map(f64::trunc),
            (Op::AND, [_, one]) if let Some(one) = one.as_real().filter(|&one| one > 0.0) => [0.0, f64::from(one)],
            (Op::MAX, [left, right]) => both(deep(left), deep(right), f64::max),
            (Op::MIN, [left, right]) => both(deep(left), deep(right), f64::min),
            (Op::ADD, [left, right]) => both(deep(left), deep(right), |left, right| left + right),
            (Op::MUL, [left, right]) => times((*left, deep(left)), (*right, deep(right))),
            (Op::MAD, [left, right, last]) => both(times((*left, deep(left)), (*right, deep(right))), deep(last), |left, right| left + right),
            (Op::DIV | Op::RCP, all) if all.iter().all(|cell| deep(cell)[0] >= 0.0) => MORE,
            (Op::DP2 | Op::DP3 | Op::DP4, all) => {
                let (left, right) = all.split_at(all.len() / 2);
                let least = left.iter().zip(right).all(|(left, right)| times((*left, deep(left)), (*right, deep(right)))[0] >= 0.0);
                if least { MORE } else { ANY }
            }
            (Op::MOVC, [_, yes, no]) => {
                let ([low, high], [least, most]) = (deep(yes), deep(no));
                [low.min(least), high.max(most)]
            }
            _ => ANY,
        }
    }
}

/// 2つの範囲の端どうしを合わせる。決まらない端は果てまで広げる。
///
/// # 契約
/// - 後: 2つの範囲の端どうしを合わせる。決まらない端は果てまで広げる @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn([f64; 2], [f64; 2], fn(f64, f64) -> f64) -> [f64; 2])]
fn both([low, high]: [f64; 2], [least, most]: [f64; 2], join: fn(f64, f64) -> f64) -> [f64; 2] {
    let (low, high) = (join(low, least), join(high, most));
    [if low.is_nan() { f64::NEG_INFINITY } else { low }, if high.is_nan() { f64::INFINITY } else { high }]
}

/// 2つの範囲の積。同じ成分どうしなら 0 以上。
///
/// # 契約
/// - 後: 2つの範囲の積。同じ成分どうしなら 0 以上 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn((Cell, [f64; 2]), (Cell, [f64; 2])) -> [f64; 2])]
fn times((one, left): (Cell, [f64; 2]), (two, right): (Cell, [f64; 2])) -> [f64; 2] {
    let ends = left.iter().flat_map(|left| right.iter().map(move |right| if *left == 0.0 || *right == 0.0 { 0.0 } else { left * right }));
    let (low, high) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), own| (low.min(own), high.max(own)));
    [if one == two { low.max(0.0) } else { low }, high]
}
