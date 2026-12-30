//! 視点と投影の行列の関数。

use sake_winapi::args::SingleBits;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Math, Target};
use crate::matrix;
use crate::projection::{self, Depth, Hand, Span};

/// 視点の行列の二つの関数の処理。実機は視点の位置だけを、答えの行を書いた後で読み直す。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外と、視点の位置か始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`]) なら `End`。入力か答えに触れられなければ access violation
/// - 後: 向き `hand` の視点の行列を答えの場所へ書き、その番地 @test(sake::guests dxnear::the_default_host_matches_windows)
fn look_at(mut math: Math<'_>, hand: Hand, (out, eye, at, up): (Va, Va, Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let eye = out.read_alone(&mut math.guest, eye)?;
    let at = out.read(&mut math.guest, at)?;
    let up = out.read(&mut math.guest, up)?;
    math.compute(out, |floats| matrix::flat(projection::look_at(floats, hand, floats.singles(eye), floats.singles(at), floats.singles(up))))
}

/// D3DXMatrixLookAtLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 左手系の視点の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn look_at_left(math: Math<'_>, args: (Va, Va, Va, Va)) -> Result<Answer, Halt> {
    look_at(math, Hand::Left, args)
}

/// D3DXMatrixLookAtRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 右手系の視点の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn look_at_right(math: Math<'_>, args: (Va, Va, Va, Va)) -> Result<Answer, Halt> {
    look_at(math, Hand::Right, args)
}

/// D3DXMatrixOrthoLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める左手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn parallel_left(mut math: Math<'_>, (out, width, height, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(projection::parallel_sized(floats, Hand::Left, [floats.single(width.0), floats.single(height.0)], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixOrthoOffCenterLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める左手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn parallel_off_center_left(mut math: Math<'_>, (out, left, right, bottom, top, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(projection::parallel_sides(floats, Hand::Left, [Span { low: floats.single(left.0), high: floats.single(right.0) }, Span { low: floats.single(bottom.0), high: floats.single(top.0) }], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixOrthoOffCenterRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める右手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn parallel_off_center_right(mut math: Math<'_>, (out, left, right, bottom, top, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(projection::parallel_sides(floats, Hand::Right, [Span { low: floats.single(left.0), high: floats.single(right.0) }, Span { low: floats.single(bottom.0), high: floats.single(top.0) }], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixOrthoRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める右手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn parallel_right(mut math: Math<'_>, (out, width, height, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(projection::parallel_sized(floats, Hand::Right, [floats.single(width.0), floats.single(height.0)], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveFovLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 縦の視野の角と比で決める左手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn perspective_fov_left(mut math: Math<'_>, (out, fov, aspect, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(projection::perspective_fov(floats, Hand::Left, floats.single(fov.0), floats.single(aspect.0), Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveFovRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 縦の視野の角と比で決める右手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn perspective_fov_right(mut math: Math<'_>, (out, fov, aspect, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(projection::perspective_fov(floats, Hand::Right, floats.single(fov.0), floats.single(aspect.0), Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める左手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn perspective_left(mut math: Math<'_>, (out, width, height, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(projection::perspective_sized(floats, Hand::Left, [floats.single(width.0), floats.single(height.0)], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveOffCenterLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める左手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn perspective_off_center_left(mut math: Math<'_>, (out, left, right, bottom, top, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(projection::perspective_sides(floats, Hand::Left, [Span { low: floats.single(left.0), high: floats.single(right.0) }, Span { low: floats.single(bottom.0), high: floats.single(top.0) }], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveOffCenterRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める右手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn perspective_off_center_right(mut math: Math<'_>, (out, left, right, bottom, top, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(projection::perspective_sides(floats, Hand::Right, [Span { low: floats.single(left.0), high: floats.single(right.0) }, Span { low: floats.single(bottom.0), high: floats.single(top.0) }], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める右手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn perspective_right(mut math: Math<'_>, (out, width, height, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    math.compute(out, |floats| matrix::flat(projection::perspective_sized(floats, Hand::Right, [floats.single(width.0), floats.single(height.0)], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}
