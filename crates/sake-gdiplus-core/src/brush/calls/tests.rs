//! 筆の関数の性質。作った筆は渡した値を持ち、替えた欄だけが変わり、NULL と他の種類の筆は何も変えない。

use proptest::prelude::*;
use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::blend::Blend;
use sake_gdiplus_rules::matrix::Order;
use sake_vector::real::Real;
use sake_winapi::args::{Color, EnumNumber, GpBrush, GpMatrix};

use super::*;
use crate::testing::{BASE, Mapped, PLACES};

mod gradient;
mod line;
mod make;
mod sharing;
mod solid;

/// 出力を書く番地。
const OUT: u32 = BASE + 128;
/// 二つ目の出力を書く番地。
const SECOND: u32 = BASE + 192;

struct World {
    made: u32,
    brushes: BTreeMap<u32, Brush>,
    matrices: BTreeMap<u32, Matrix>,
    paths: BTreeMap<u32, Path>,
    memory: Mapped,
}

impl World {
    fn new() -> World {
        World { made: 0, brushes: BTreeMap::new(), matrices: BTreeMap::new(), paths: BTreeMap::new(), memory: Mapped::new(&[0; PLACES]) }
    }

    fn state(&mut self, running: bool) -> State<'_> {
        State { running, made: &mut self.made, brushes: &mut self.brushes, matrices: &mut self.matrices, paths: &self.paths, guest: self.memory.guest() }
    }

    /// `OUT` に書かれた値。
    fn told(&self, at: u32) -> u32 {
        self.memory.read(at).unwrap_or(0)
    }

    /// 表にある筆 `handle`。
    fn brush(&self, handle: GpBrush) -> Option<&Brush> {
        self.brushes.get(&handle.0)
    }

    /// 行列の表に `matrix` を置く。
    fn matrix(&mut self, matrix: Matrix) -> GpMatrix {
        self.matrices.insert(1000, matrix);
        GpMatrix(1000)
    }
}

fn status(status: Status) -> Answer {
    Answer::new(status.code())
}

const OK: Status = Status::Ok;

fn real(value: i16) -> Real {
    Real::from_int(i32::from(value))
}

fn order(append: bool) -> (EnumNumber, Order) {
    if append { (EnumNumber(1), Order::Append) } else { (EnumNumber(0), Order::Prepend) }
}
