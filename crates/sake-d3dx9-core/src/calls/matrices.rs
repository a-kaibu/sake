//! 行列を作る関数。

use sake_float::{Floats, Raised};
use sake_winapi::args::SingleBits;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Math, Target, read_words, refused};
use crate::cases::D3dx9Case;
use crate::matrix::{self, Inverse};
use crate::rotation::{self, Planar, Turn};
use sake_float::Angle;

/// 二次元の変換の後半の引数。
///
/// # 契約
/// - 後: 同じ値の、回転の中心・角・平行移動 @test(sake::guests dxmath::the_default_host_matches_windows)
fn turn(floats: Floats, center: Option<[u32; 2]>, angle: u32, shift: Option<[u32; 2]>) -> Turn {
    Turn { center: center.map(|words| floats.singles(words)), angle: floats.single(angle), shift: shift.map(|words| floats.singles(words)) }
}

/// D3DXMatrixAffineTransformation2D。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 倍率 (x と y に同じ)・回転の中心・角・平行移動を順に合わせた行列を書き、その番地。NULL の部分は無いものとする。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn matrix_affine2d(mut math: Math<'_>, (out, scale, center, angle, shift): (Va, SingleBits, Va, SingleBits, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let (center, shift) = (out.read_alone_or_none(&mut math.guest, center)?, out.read_alone_or_none(&mut math.guest, shift)?);
    math.compute(out, |floats| {
        let start = matrix::scaling(floats, floats.single(scale.0), floats.single(scale.0), floats.one());
        matrix::flat(rotation::turned(floats, start, &turn(floats, center, angle.0, shift), Planar::Affine))
    })
}

/// D3DXMatrixDeterminant。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力に触れられなければ access violation
/// - 後: 行列式を x87 の ST(0) に積む。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn matrix_determinant(mut math: Math<'_>, (matrix,): (Va,)) -> Result<Answer, Halt> {
    let matrix = read_words(&mut math.guest, matrix)?;
    let floats = math.floats()?;
    let determinant = matrix::determinant(matrix::read(floats, matrix));
    math.settle(Raised::of(&[determinant]))?;
    math.push_single(determinant.bits())?;
    Ok(Answer::new(0))
}

/// D3DXMatrixInverse。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 逆行列を答えの場所へ、行列式を (出力先が NULL でなければ) 書き、答えの番地。行列式が 0 か NaN なら何も書かず 0。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn matrix_inverse(mut math: Math<'_>, (out, determinant, matrix): (Va, Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let matrix = out.read(&mut math.guest, matrix)?;
    let floats = math.floats()?;
    let Inverse { matrix: inverse, determinant: value } = matrix::inverse(matrix::read(floats, matrix));
    let Some(inverse) = inverse else {
        math.settle(Raised::of(&[value]))?;
        return Ok(Answer::new(0));
    };
    if determinant.get() != 0 && out.covers::<1>(determinant) {
        return Err(refused(D3dx9Case::OverlappedOut));
    }
    if determinant.get() != 0 {
        math.store(determinant, [value])?;
    }
    math.answer(out, matrix::flat(inverse))
}

/// D3DXMatrixMultiply。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 二つの行列の積を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn matrix_multiply(mut math: Math<'_>, (out, first, second): (Va, Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let first = out.read(&mut math.guest, first)?;
    let second = out.read(&mut math.guest, second)?;
    math.compute(out, |floats| matrix::flat(matrix::multiply(&matrix::read(floats, first), &matrix::read(floats, second))))
}

/// D3DXMatrixMultiplyTranspose。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 二つの行列の積を転置した行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn matrix_multiply_transpose(mut math: Math<'_>, (out, first, second): (Va, Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let first = out.read(&mut math.guest, first)?;
    let second = out.read(&mut math.guest, second)?;
    math.compute(out, |floats| matrix::flat(matrix::transpose(matrix::multiply(&matrix::read(floats, first), &matrix::read(floats, second)))))
}

/// D3DXMatrixRotationAxis。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 軸の回りの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn matrix_rotation_axis(mut math: Math<'_>, (out, axis, angle): (Va, Va, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let axis = out.read(&mut math.guest, axis)?;
    math.compute(out, |floats| matrix::flat(rotation::rotation_axis(floats, floats.singles(axis), floats.single(angle.0))))
}

/// D3DXMatrixRotationQuaternion。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 四元数の回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn matrix_rotation_quaternion(mut math: Math<'_>, (out, quaternion): (Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let quaternion = out.read(&mut math.guest, quaternion)?;
    math.compute(out, |floats| matrix::flat(rotation::rotation_quaternion(floats, floats.singles(quaternion))))
}

/// D3DXMatrixRotationX。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: x 軸の回りの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn matrix_rotation_x(mut math: Math<'_>, (out, angle): (Va, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(rotation::rotation_x(floats, floats.single(angle.0))))
}

/// D3DXMatrixRotationY。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: y 軸の回りの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn matrix_rotation_y(mut math: Math<'_>, (out, angle): (Va, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(rotation::rotation_y(floats, floats.single(angle.0))))
}

/// D3DXMatrixRotationYawPitchRoll。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 偏揺れ・縦揺れ・横揺れの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn matrix_yaw_pitch_roll(mut math: Math<'_>, (out, yaw, pitch, roll): (Va, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(rotation::rotation_quaternion(floats, rotation::quaternion_yaw_pitch_roll(floats.single(yaw.0).copied(), floats.single(pitch.0).copied(), floats.single(roll.0).copied()))))
}

/// D3DXMatrixRotationZ。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: z 軸の回りの回転の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn matrix_rotation_z(mut math: Math<'_>, (out, angle): (Va, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(rotation::rotation_z(floats, floats.single(angle.0), Angle::First)))
}

/// D3DXMatrixScaling。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 拡大の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn matrix_scaling(mut math: Math<'_>, (out, x, y, z): (Va, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(matrix::scaling(floats, floats.single(x.0), floats.single(y.0), floats.single(z.0))))
}

/// D3DXMatrixTransformation2D。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 拡大の中心・向き・倍率、回転の中心・角、平行移動を順に合わせた行列を書き、その番地。NULL の部分は無いものとする。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn matrix_transformation2d(mut math: Math<'_>, (out, stretch_center, stretch_angle, scale, center, angle, shift): (Va, Va, SingleBits, Va, Va, SingleBits, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let (stretch_center, scale) = (out.read_alone_or_none(&mut math.guest, stretch_center)?, out.read_alone_or_none(&mut math.guest, scale)?);
    let (center, shift) = (out.read_alone_or_none(&mut math.guest, center)?, out.read_alone_or_none(&mut math.guest, shift)?);
    math.compute(out, |floats| {
        let start = match scale {
            Some(scale) => rotation::stretched(floats, &rotation::Stretch {
                center: stretch_center.map(|words| floats.singles(words)),
                angle: floats.single(stretch_angle.0),
                scale: floats.singles(scale),
            }),
            None => matrix::identity(floats),
        };
        matrix::flat(rotation::turned(floats, start, &turn(floats, center, angle.0, shift), Planar::Full))
    })
}

/// D3DXMatrixTranslation。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 平行移動の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn matrix_translation(mut math: Math<'_>, (out, x, y, z): (Va, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(matrix::translation(floats, floats.single(x.0), floats.single(y.0), floats.single(z.0))))
}

/// D3DXMatrixTranspose。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 転置した行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn matrix_transpose(mut math: Math<'_>, (out, from): (Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let words = out.read(&mut math.guest, from)?;
    math.compute(out, |floats| {
        let matrix = matrix::read(floats, words);
        matrix::flat(if from == out.at() { matrix::transpose_in_place(matrix) } else { matrix::copied(matrix::transpose(matrix)) })
    })
}
