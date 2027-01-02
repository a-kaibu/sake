//! 範囲の関数の性質: 出力先に規則の答えを書き、NULL とペンは断る。範囲の形は `sake-gdiplus-rules` が確かめる。

use proptest::prelude::*;
use sake_gdiplus_rules::Point;
use sake_vector::real::Real;

use super::*;
use crate::testing::{BASE, Mapped, PLACES};

proptest! {
    #[test]
    fn a_path_tells_its_bounds(values in prop::collection::vec((-100_i32..100, -100_i32..100), 1..5), shift in -50_i32..50) {
        let points: Vec<_> = values.iter().map(|&(x, y)| Point { x: Real::from_int(x), y: Real::from_int(y) }).collect();
        let path = Path::of(0, &points, &vec![1; points.len()]);
        let matrix = Matrix::of([1, 0, 0, 1, shift, 0].map(Real::from_int));
        let (paths, matrices) = (BTreeMap::from([(1, path.clone())]), BTreeMap::from([(2, matrix)]));
        let mut memory = Mapped::new(&[7; PLACES]);
        let ask = (GpPath(1), Va::new(BASE), GpMatrix(2), Va::new(0));
        prop_assert_eq!(get_path_world_bounds(State { paths: &paths, matrices: &matrices, guest: memory.guest() }, ask), Ok(Answer::new(Status::Ok.code())));
        let written = [0, 4, 8, 12].map(|at| memory.read(BASE.wrapping_add(at)));
        prop_assert_eq!(written, path.bounds(Some(&matrix)).map(|value| Some(value.bits())));
        let ask = (GpPath(1), Va::new(0), GpMatrix(0), Va::new(0));
        prop_assert_eq!(get_path_world_bounds(State { paths: &paths, matrices: &matrices, guest: memory.guest() }, ask), Ok(Answer::new(Status::InvalidParameter.code())));
        let ask = (GpPath(1), Va::new(BASE), GpMatrix(0), Va::new(BASE));
        prop_assert_eq!(get_path_world_bounds(State { paths: &paths, matrices: &matrices, guest: memory.guest() }, ask), Err(Halt::Refused(GdiplusCase::PathBoundsPen.into())));
    }
}
