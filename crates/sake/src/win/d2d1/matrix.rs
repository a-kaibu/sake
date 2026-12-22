//! 3 行 2 列の行列 (D2D1_MATRIX_3X2_F) とベクトルの長さの規則。
//!
//! 式と計算の順は Windows 実機の出力 (guest/d2dmath.golden) の全てのビットと照らして決めた。

use super::single::{Single, Trig};

/// 行列の要素 (m11、m12、m21、m22、dx、dy の順)。
pub(super) type Matrix = [Single; 6];

/// 一回り (度)。
const TURN: Single = Single::of(360.0);
/// 直角 (度)。
const RIGHT: Single = Single::of(90.0);
/// 直角の二倍 (度)。
const HALF_TURN: Single = Single::of(180.0);
/// 直角の三倍 (度)。
const THREE_RIGHTS: Single = Single::of(270.0);
/// 一度のラジアン (単精度の π / 180)。
const DEGREE: Single = Single::of(core::f32::consts::PI / 180.0);

/// 0 以上 360 以下の度 `angle` の正弦と余弦。
///
/// # 契約
/// - 後: 直角の倍数なら正確な値、他はラジアンに直して計算した値 @kani(d2d_right_angles) @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Single) -> (Single, Single))]
pub(super) fn sine_cosine(angle: Single) -> (Single, Single) {
    let minus_one = Single::ONE.negated();
    if angle == Single::ZERO || angle == Single::ZERO.negated() || angle == TURN {
        (Single::ZERO, Single::ONE)
    } else if angle == RIGHT {
        (Single::ONE, Single::ZERO)
    } else if angle == HALF_TURN {
        (Single::ZERO, minus_one)
    } else if angle == THREE_RIGHTS {
        (minus_one, Single::ZERO)
    } else {
        let radians = angle.times(DEGREE);
        (radians.trig(Trig::Sin), radians.trig(Trig::Cos))
    }
}

/// D2D1MakeRotateMatrix: 点 (`x`, `y`) の周りの、度 `angle` の回転。
///
/// # 契約
/// - 後: 角を一回りの中に直した回転の行列 @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Single, Single, Single) -> [Single; 6])]
pub(super) fn rotation(angle: Single, x: Single, y: Single) -> Matrix {
    let rest = angle.remainder(TURN);
    let rest = if rest.below(Single::ZERO) { rest.plus(TURN) } else { rest };
    let (sine, cosine) = sine_cosine(rest);
    let back = sine.negated();
    let dx = x.times(Single::ONE.minus(cosine)).minus(y.times(back));
    let dy = y.times(Single::ONE.minus(cosine)).minus(x.times(sine));
    [cosine, sine, back, cosine, dx, dy]
}

/// D2D1MakeSkewMatrix: 点 (`x`, `y`) を動かさない、度 `angle_x` と `angle_y` の傾け。
///
/// # 契約
/// - 後: 傾けの行列 @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Single, Single, Single, Single) -> [Single; 6])]
pub(super) fn skew(angle_x: Single, angle_y: Single, x: Single, y: Single) -> Matrix {
    let across = angle_x.times(DEGREE).trig(Trig::Tan);
    let down = angle_y.times(DEGREE).trig(Trig::Tan);
    let dx = x.minus(x.plus(y.times(across)));
    let dy = y.minus(x.times(down).plus(y));
    [Single::ONE, down, across, Single::ONE, dx, dy]
}

/// 行列 `matrix` の行列式の逆数。
///
/// # 契約
/// - 拒む: 逆数が有限でなければ (行列式が 0、小さすぎる、NaN) `None`
/// - 後: 有限の逆数 (行列式が無限大なら 0) @kani(d2d_inverse_agrees_with_invertible) @test(sake::guests d2dmath::the_default_host_matches_windows)
/// - 失敗: 何も変えない
#[flux_rs::spec(fn([Single; 6]) -> Option<Single>)]
fn reciprocal([m11, m12, m21, m22, _, _]: Matrix) -> Option<Single> {
    let scale = Single::ONE.over(m11.times(m22).minus(m12.times(m21)));
    scale.is_finite().then_some(scale)
}

/// D2D1IsMatrixInvertible: 行列 `matrix` に逆行列があるか。
///
/// # 契約
/// - 後: 行列式の逆数が有限なら `true` @kani(d2d_inverse_agrees_with_invertible) @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn([Single; 6]) -> bool)]
pub(super) fn invertible(matrix: Matrix) -> bool {
    reciprocal(matrix).is_some()
}

/// D2D1InvertMatrix: 行列 `matrix` の逆行列。
///
/// # 契約
/// - 拒む: [`invertible`] でなければ `None`
/// - 後: 余因子に行列式の逆数を掛けた行列 @kani(d2d_inverse_agrees_with_invertible) @test(sake::guests d2dmath::the_default_host_matches_windows)
/// - 失敗: 何も変えない
#[flux_rs::spec(fn([Single; 6]) -> Option<[Single; 6]>)]
pub(super) fn inverse(matrix: Matrix) -> Option<Matrix> {
    let scale = reciprocal(matrix)?;
    let [m11, m12, m21, m22, dx, dy] = matrix;
    Some([
        m22.times(scale),
        m12.negated().times(scale),
        m21.negated().times(scale),
        m11.times(scale),
        m21.times(dy).minus(m22.times(dx)).times(scale),
        m12.times(dx).minus(m11.times(dy)).times(scale),
    ])
}

/// D2D1Vec3Length: ベクトル (`x`, `y`, `z`) の長さ。
///
/// # 契約
/// - 後: 単精度で計算した二乗の和の平方根 @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Single, Single, Single) -> Single)]
pub(super) fn length(x: Single, y: Single, z: Single) -> Single {
    x.times(x).plus(y.times(y)).plus(z.times(z)).root()
}
