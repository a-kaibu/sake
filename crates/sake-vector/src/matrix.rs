//! 3 行 2 列の行列 (D2D1_MATRIX_3X2_F) とベクトルの長さの規則。
//!
//! 式と計算の順は Windows 実機の出力 (guest/d2dmath.golden) の全てのビットと照らして決めた。

use sake_cpu::f80::Function;

use crate::real::{RADIANS, Real};

/// 行列の要素 (m11、m12、m21、m22、dx、dy の順)。
pub type Matrix = [Real; 6];

/// 何も変えない行列。
pub const IDENTITY: Matrix = [Real::ONE, Real::ZERO, Real::ZERO, Real::ONE, Real::ZERO, Real::ZERO];

/// 一回り (度)。
const TURN: Real = Real::of(360.0);
/// 直角 (度)。
const RIGHT: Real = Real::of(90.0);
/// 直角の二倍 (度)。
const HALF_TURN: Real = Real::of(180.0);
/// 直角の三倍 (度)。
const THREE_RIGHTS: Real = Real::of(270.0);

/// 0 以上 360 以下の度 `angle` の正弦と余弦。小さい負の角に一回りを足して丸めた 360 は、直角の倍数として扱わない
/// (guest/d2dmath.golden の -1e-10 度)。
///
/// # 契約
/// - 後: 0・90・180・270 なら正確な値、他はラジアンに直して計算した値 @kani(d2d_right_angles) @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Real) -> (Real, Real))]
#[must_use]
pub fn sine_cosine(angle: Real) -> (Real, Real) {
    let minus_one = -Real::ONE;
    if angle.is_zero() {
        (Real::ZERO, Real::ONE)
    } else if angle == RIGHT {
        (Real::ONE, Real::ZERO)
    } else if angle == HALF_TURN {
        (Real::ZERO, minus_one)
    } else if angle == THREE_RIGHTS {
        (minus_one, Real::ZERO)
    } else {
        angle.sin_cos_degrees()
    }
}

/// D2D1MakeRotateMatrix: 点 (`x`, `y`) の周りの、度 `angle` の回転。
///
/// # 契約
/// - 後: 角を一回りの中に直した回転の行列 @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Real, Real, Real) -> [Real; 6])]
#[must_use]
pub fn rotation(angle: Real, x: Real, y: Real) -> Matrix {
    let rest = angle.remainder(TURN);
    let rest = if rest.below(Real::ZERO) { rest + TURN } else { rest };
    let (sine, cosine) = sine_cosine(rest);
    let back = -sine;
    let kept = Real::ONE - cosine;
    let dx = kept * x - y * back;
    let dy = kept * y - x * sine;
    [cosine, sine, back, cosine, dx, dy]
}

/// 行列の積 (点に `first`、`then` の順に掛ける)。
///
/// # 契約
/// - 後: 単精度の積。NaN どうしでは、m12 だけが後の項の NaN を残す (Windows の命令の順) @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn([Real; 6], [Real; 6]) -> [Real; 6])]
#[must_use]
pub fn product([a11, a12, a21, a22, ax, ay]: Matrix, [b11, b12, b21, b22, bx, by]: Matrix) -> Matrix {
    [
        a11 * b11 + b21 * a12,
        b22 * a12 + a11 * b12,
        a21 * b11 + b21 * a22,
        a21 * b12 + b22 * a22,
        ax * b11 + b21 * ay + bx,
        ax * b12 + b22 * ay + by,
    ]
}

/// 度 `angle` の傾けの係数。
///
/// # 契約
/// - 後: 一回りで割った余り (符号は角のもの) の正接。0 の符号は、余りの 0 の符号 @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Real) -> Real)]
fn slope(angle: Real) -> Real {
    (angle.remainder(TURN) * RADIANS).trig(Function::Tan).0
}

/// D2D1MakeSkewMatrix: 点 (`x`, `y`) を動かさない、度 `angle_x` と `angle_y` の傾け。
///
/// # 契約
/// - 後: 二つの角の [`slope`] を係数とする [`leaning`] @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Real, Real, Real, Real) -> [Real; 6])]
#[must_use]
pub fn skew(angle_x: Real, angle_y: Real, x: Real, y: Real) -> Matrix {
    leaning(slope(angle_x), slope(angle_y), x, y)
}

/// 点 (`x`, `y`) を動かさない、横の係数 `along` と縦の係数 `down` の傾け。
///
/// # 契約
/// - 後: 傾けの行列。点が原点でなければ、原点へ移す行列・傾け・戻す行列の積 (NaN と無限大は積で他の要素にも広がる) @kani(d2d_leaning_fixes_its_center) @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Real, Real, Real, Real) -> [Real; 6])]
#[must_use]
pub fn leaning(along: Real, down: Real, x: Real, y: Real) -> Matrix {
    let (zero, one) = (Real::ZERO, Real::ONE);
    let shape = [one, down, along, one, zero, zero];
    if x.is_zero() && y.is_zero() {
        return shape;
    }
    product(product([one, zero, zero, one, -x, -y], shape), [one, zero, zero, one, x, y])
}

/// 行列 `matrix` の行列式の逆数。
///
/// # 契約
/// - 拒む: 逆数が有限でなければ (行列式が 0、小さすぎる、NaN) `None`
/// - 後: 有限の逆数 (行列式が無限大なら 0) @kani(d2d_invertible_diagonals) @test(sake::guests d2dmath::the_default_host_matches_windows)
/// - 失敗: 何も変えない
#[flux_rs::spec(fn([Real; 6]) -> Option<Real>)]
fn reciprocal([m11, m12, m21, m22, _, _]: Matrix) -> Option<Real> {
    let scale = Real::ONE / (m11 * m22 - m12 * m21);
    scale.is_finite().then_some(scale)
}

/// D2D1IsMatrixInvertible: 行列 `matrix` に逆行列があるか。
///
/// # 契約
/// - 後: 行列式の逆数が有限なら `true` @kani(d2d_invertible_diagonals) @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn([Real; 6]) -> bool)]
#[must_use]
pub fn invertible(matrix: Matrix) -> bool {
    reciprocal(matrix).is_some()
}

/// D2D1InvertMatrix: 行列 `matrix` の逆行列。
///
/// # 契約
/// - 拒む: [`invertible`] でなければ `None`
/// - 後: 余因子に行列式の逆数を掛けた行列 @test(sake::guests d2dmath::the_default_host_matches_windows)
/// - 失敗: 何も変えない
#[flux_rs::spec(fn([Real; 6]) -> Option<[Real; 6]>)]
#[must_use]
pub fn inverse(matrix: Matrix) -> Option<Matrix> {
    let scale = reciprocal(matrix)?;
    let [m11, m12, m21, m22, dx, dy] = matrix;
    Some([
        m22 * scale,
        -m12 * scale,
        -m21 * scale,
        m11 * scale,
        (m21 * dy - m22 * dx) * scale,
        (m12 * dx - m11 * dy) * scale,
    ])
}

/// D2D1Vec3Length: ベクトル (`x`, `y`, `z`) の長さ。
///
/// # 契約
/// - 後: 単精度で計算した二乗の和の平方根 @test(sake::guests d2dmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(Real, Real, Real) -> Real)]
#[must_use]
pub fn length(x: Real, y: Real, z: Real) -> Real {
    (x * x + y * y + z * z).root()
}
