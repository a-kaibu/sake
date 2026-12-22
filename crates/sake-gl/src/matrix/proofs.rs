//! 回転の行列の Kani の証明。

use super::Matrix;

/// 長さ 0 の軸は対角をコサインにするだけで、座標の軸の周りの回転はその軸を動かさず、残りの二つの向きだけを回す。
#[kani::proof]
#[kani::unwind(5)]
fn gl_matrix_rotation() {
    let (s, c): (f32, f32) = kani::any();
    kani::assume((-1.0..=1.0).contains(&s) && (-1.0..=1.0).contains(&c));
    let last = [0.0, 0.0, 0.0, 1.0];
    assert!(Matrix::turned([0.0; 3], s, c) == Matrix([[c, 0.0, 0.0, 0.0], [0.0, c, 0.0, 0.0], [0.0, 0.0, c, 0.0], last]));
    assert!(Matrix::turned([1.0, 0.0, 0.0], s, c) == Matrix([[1.0, 0.0, 0.0, 0.0], [0.0, c, s, 0.0], [0.0, -s, c, 0.0], last]));
    assert!(Matrix::turned([0.0, 1.0, 0.0], s, c) == Matrix([[c, 0.0, -s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], last]));
    assert!(Matrix::turned([0.0, 0.0, 1.0], s, c) == Matrix([[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], last]));
}
