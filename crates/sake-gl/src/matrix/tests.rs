use super::{Matrix, Planes};
use crate::error::GlError;
use crate::number::narrow;

/// kikizake の opengl の matrix-* (Windows 実機): 名前、掛けた順の操作、glGetFloatv の 16 の語、glGetError。
const MEASURED: &str = include_str!("measured.tsv");

fn columns(words: &[f32]) -> Matrix {
    let mut matrix = Matrix::IDENTITY;
    for (column, words) in matrix.0.iter_mut().zip(words.as_chunks::<4>().0) {
        *column = *words;
    }
    matrix
}

fn planes(v: &[f64]) -> Planes {
    let [left, right, bottom, top, near, far] = v.try_into().unwrap();
    Planes { left, right, bottom, top, near, far }
}

fn step(top: Matrix, operation: &str) -> Matrix {
    let mut parts = operation.split(' ');
    let name = parts.next().unwrap();
    let wide = parts.map(|part| part.parse::<f64>().unwrap()).collect::<Vec<_>>();
    let v = wide.iter().map(|value| narrow(*value)).collect::<Vec<_>>();
    match name {
        "loadidentity" => Matrix::IDENTITY,
        "load" => columns(&v),
        "mult" => top.times(&columns(&v)),
        "translate" => top.times(&Matrix::translation(v[0], v[1], v[2])),
        "scale" => top.scaled(v[0], v[1], v[2]),
        "rotate" => top.times(&Matrix::rotation(v[0], v[1], v[2], v[3])),
        "ortho" => top.times(&Matrix::ortho(&planes(&wide)).unwrap()),
        "frustum" => top.times(&Matrix::frustum(&planes(&wide)).unwrap()),
        other => panic!("{other}"),
    }
}

#[test]
fn steps_match_the_measured_bits() {
    assert_eq!(MEASURED.lines().count(), 40);
    for line in MEASURED.lines() {
        let [name, operations, bits, "0"] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let got = operations.split("; ").fold(Matrix::IDENTITY, step);
        let got = got.0.iter().flatten().map(|value| format!("{:08x}", value.to_bits())).collect::<Vec<_>>().join(" ");
        assert_eq!(got, bits, "{name}: {operations}");
    }
}

#[test]
fn products_keep_the_sign_of_zero() {
    let minus = Matrix([[-0.0; 4]; 4]);
    assert!(minus.apply([1.0; 4]).iter().all(|value| value.to_bits() == (-0.0f32).to_bits()));
    assert_eq!(minus.times(&Matrix::IDENTITY), Matrix([[0.0; 4]; 4]));
}

#[test]
fn projections_are_rounded_once() {
    let good = Planes { left: -1.0, right: 2.0, bottom: -3.0, top: 1.0, near: 0.1, far: 7.0 };
    assert_eq!(Matrix::ortho(&good).unwrap().0[2][2].to_bits(), narrow(-2.0 / (7.0 - 0.1)).to_bits());
    for bad in [Planes { right: -1.0, ..good }, Planes { top: -3.0, ..good }, Planes { far: 0.1, ..good }] {
        assert_eq!(Matrix::ortho(&bad), Err(GlError::InvalidValue));
        assert_eq!(Matrix::frustum(&bad), Err(GlError::InvalidValue));
    }
    for behind in [Planes { near: 0.0, ..good }, Planes { near: -1.0, ..good }, Planes { far: -7.0, ..good }] {
        assert!(Matrix::ortho(&behind).is_ok());
        assert_eq!(Matrix::frustum(&behind), Err(GlError::InvalidValue));
    }
}

#[test]
fn transposing_twice_changes_nothing() {
    let matrix = Matrix::rotation(30.0, 1.0, 2.0, 3.0).times(&Matrix::translation(4.0, 5.0, 6.0));
    assert_ne!(matrix.transposed(), matrix);
    assert_eq!(matrix.transposed().transposed(), matrix);
}

#[test]
fn only_xy_mixing_is_named() {
    let turn = Matrix::rotation(90.0, 0.0, 0.0, 1.0);
    assert!(turn.mixes_only_xy());
    assert!(!Matrix::IDENTITY.mixes_only_xy());
    assert!(!Matrix::rotation(90.0, 1.0, 0.0, 0.0).mixes_only_xy());
    for (column, row) in [(0, 2), (0, 3), (1, 2), (1, 3), (2, 0), (2, 1), (2, 3), (3, 3)] {
        let mut other = turn;
        other.0[column][row] = 2.0;
        assert!(!other.mixes_only_xy(), "{column} {row}");
    }
}

#[test]
fn inverses_undo_the_matrix() {
    let shift = Matrix::translation(1.0, 2.0, 4.0).times(&Matrix::IDENTITY.scaled(2.0, 4.0, 8.0));
    let any = Matrix([[1.0, 2.0, 0.0, 1.0], [0.0, 1.0, 3.0, 2.0], [4.0, 0.0, 1.0, 0.0], [2.0, 5.0, 1.0, 3.0]]);
    let slant = Matrix([[1.0, 2.0, 0.0, 0.0], [0.0, 1.0, 3.0, 0.0], [4.0, 0.0, 1.0, 0.0], [2.0, 5.0, 1.0, 1.0]]);
    for matrix in [Matrix::IDENTITY, shift, any, slant] {
        let Matrix(back) = matrix.times(&matrix.inverse_transposed().unwrap().transposed());
        let Matrix(unit) = Matrix::IDENTITY;
        for (got, want) in back.iter().flatten().zip(unit.iter().flatten()) {
            assert!((got - want).abs() < 1e-5, "{matrix:?}: {back:?}");
        }
    }
    assert_eq!([Matrix::IDENTITY.scaled(1.0, 0.0, 1.0), Matrix([[1.0; 4]; 4])].map(|matrix| matrix.inverse_transposed()), [None, None]);
}

#[test]
fn vertices_start_from_their_w() {
    let matrix = Matrix([[1e8, 1.0, 0.0, 0.0], [-1e8, 2.0, 0.0, 0.0], [0.0, 3.0, 1.0, 0.0], [1.0, 4.0, 0.0, 1.0]]);
    // 1 は 1e8 に足すと消えるので、w の積から足すと 0、x の積から足すと 1 になる。
    assert_eq!((matrix.project([1.0; 4]), matrix.apply([1.0; 4])), ([0.0, 10.0, 1.0, 1.0], [1.0, 10.0, 1.0, 1.0]));
}

proptest::proptest! {
    /// 並びの順の四つずつが、行列の列になる。
    #[test]
    fn columns_fill_the_matrix_in_order(first in -100_i16..100) {
        let mut parts = [0.0_f32; 16];
        for (at, part) in (0_i16..).zip(&mut parts) {
            *part = f32::from(first.saturating_add(at));
        }
        let Matrix(columns) = Matrix::columns(parts);
        for (column, expected) in columns.iter().zip(parts.as_chunks::<4>().0) {
            proptest::prop_assert_eq!(column, expected);
        }
    }
}

#[test]
fn pack_steps_match_the_measured_bits() {
    // guest/gl2matrices.golden の quarter=10。単精度のラジアンの余弦は 0 でない。
    let Matrix([_, [_, c, s, _], _, _]) = Matrix::turned_by_pack([90.0, 1.0, 0.0, 0.0]).unwrap();
    assert_eq!((c.to_bits(), s.to_bits()), (0xb33b_bd2e, 1.0f32.to_bits()));
}

#[test]
fn short_axes_turn_nothing() {
    assert_eq!(Matrix::turned_by_pack([30.0, 0.0, 0.0, 0.0]), None);
    assert_eq!(Matrix::turned_by_pack([30.0, 1.0e-5, 1.0e-5, 0.0]), None);
    assert!(Matrix::turned_by_pack([30.0, 0.0, 0.0, 1.0e-6]).is_some());
}

#[test]
fn pack_projections_match_the_measured_bits() {
    let cube = Planes { left: -1.0, right: 1.0, bottom: -1.0, top: 1.0, near: -1.0, far: 1.0 };
    assert_eq!(Matrix::ortho_of_pack(&cube), Ok(Matrix([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, -1.0, 0.0], [-0.0, -0.0, -0.0, 1.0]])));
    let flat = Planes { right: -1.0, ..cube };
    assert_eq!(Matrix::ortho_of_pack(&flat), Err(GlError::InvalidValue));
    assert_eq!(Matrix::frustum_of_pack(&cube), Err(GlError::InvalidValue));
    let view = Planes { near: 1.0, far: 3.0, ..cube };
    assert_eq!(Matrix::frustum_of_pack(&view), Ok(Matrix([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, -2.0, -1.0], [0.0, 0.0, -3.0, 0.0]])));
}

#[test]
fn pack_translations_keep_the_other_columns() {
    let flipped = Matrix::IDENTITY.scaled(-1.0, -1.0, -1.0);
    let moved = flipped.translated_by_pack([2.0, 3.0, 4.0]);
    let Matrix([a, _, _, d]) = moved;
    assert_eq!((a.map(f32::to_bits), d), (flipped.0[0].map(f32::to_bits), [-2.0, -3.0, -4.0, 1.0]));
}
