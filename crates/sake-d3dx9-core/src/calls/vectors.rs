//! ベクトルの関数。

use sake_float::{Floats, Single};
use sake_winapi::args::DataLength;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Math, Target, transform_each};
use crate::cases::D3dx9Case;
use crate::matrix::{self, Matrix};
use crate::projection::{self, Irreversible, Placed, Viewport, ViewportWords};
use crate::vector::{self, Route};
use super::refused;

/// 要素一つを行列 (三つ目の引数) で `rule` に通して、答えの場所へ書く。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`]) なら止まる。触れられなければ access violation
/// - 後: `rule` の答えの語を書き、答えは答えの番地 @test(super::tests::every_function_writes_only_its_answer)
fn transformed<const I: usize, const O: usize>(mut math: Math<'_>, (out, element, matrix): (Va, Va, Va), rule: fn([Single; I], &Matrix, Route) -> [Single; O]) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let route = Route::of(matrix);
    let element = out.read(&mut math.guest, element)?;
    let matrix = out.read(&mut math.guest, matrix)?;
    math.compute(out, |floats| rule(floats.singles(element), &matrix::read(floats, matrix), route))
}

/// D3DXVec2Normalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にしたベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn vec2_normalize(mut math: Math<'_>, (out, vector): (Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let vector = out.read(&mut math.guest, vector)?;
    math.compute(out, |floats| vector::normalize2(floats, floats.singles(vector)))
}

/// D3DXVec2Transform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した点の四成分を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn vec2_transform(math: Math<'_>, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    transformed(math, args, vector::transform2)
}

/// D3DXVec2TransformArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
pub fn vec2_transform_array(math: Math<'_>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Answer, Halt> {
    transform_each::<2, 4>(math, args, vector::transform2)
}

/// D3DXVec2TransformCoord。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換して w で割った点を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn vec2_transform_coord(math: Math<'_>, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    transformed(math, args, vector::coord2)
}

/// D3DXVec2TransformCoordArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点 (w で割る)を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
pub fn vec2_transform_coord_array(math: Math<'_>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Answer, Halt> {
    transform_each::<2, 2>(math, args, vector::coord2)
}

/// D3DXVec2TransformNormal。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した向きを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn vec2_transform_normal(math: Math<'_>, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    transformed(math, args, vector::normal2)
}

/// D3DXVec2TransformNormalArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの向きを一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
pub fn vec2_transform_normal_array(math: Math<'_>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Answer, Halt> {
    transform_each::<2, 2>(math, args, vector::normal2)
}

/// D3DXVec3Normalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にしたベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn vec3_normalize(mut math: Math<'_>, (out, vector): (Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let vector = out.read(&mut math.guest, vector)?;
    math.compute(out, |floats| vector::normalize3(floats, floats.singles(vector)))
}

/// 点を射影するか戻す規則。
type ThroughScene = fn(Floats, [Single; 3], Option<Viewport>, [Option<Placed>; 3]) -> Result<[Single; 3], Irreversible>;

/// 画面 `viewport` と行列 (NULL なら無い) を読み、点を `rule` で写して書く。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、戻せない射影 ([`D3dx9Case::SingularUnproject`]) なら `End`
/// - 後: `rule` の答えの語を書き、答えは `out`。NULL の画面と行列は無いものとする @test(sake::guests dxnear::the_default_host_matches_windows)
fn through_scene(mut math: Math<'_>,
    (out, point, viewport, projection, view, world): (Va, Va, Va, Va, Va, Va),
    rule: ThroughScene,
) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let [first, second, third] = [world, view, projection].map(Route::of);
    let (viewport, projection) = (out.read_alone_or_none(&mut math.guest, viewport)?, out.read_or_none(&mut math.guest, projection)?);
    let (view, world) = (out.read_or_none(&mut math.guest, view)?, out.read_or_none(&mut math.guest, world)?);
    let point = out.read(&mut math.guest, point)?;
    let floats = math.floats()?;
    let matrices = [(world, first), (view, second), (projection, third)]
        .map(|(words, route)| words.map(|words| Placed { matrix: matrix::read(floats, words), route }));
    match rule(floats, floats.singles(point), viewport.map(|[left, top, width, height, near, far]| Viewport::read(floats, ViewportWords { left, top, width, height, near, far })), matrices) {
        Ok(moved) => math.answer(out, moved),
        Err(Irreversible) => Err(refused(D3dx9Case::SingularUnproject)),
    }
}

/// D3DXVec3Project。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 点を世界・視点・射影の行列で変換し、ビューポートの画面の座標にして書き、答えの番地。NULL の行列とビューポートは無いものとする。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn vec3_project(math: Math<'_>, args: (Va, Va, Va, Va, Va, Va)) -> Result<Answer, Halt> {
    through_scene(math, args, |floats, point, viewport, matrices| Ok(projection::project(floats, point, viewport, matrices)))
}

/// D3DXVec3Transform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した点の四成分を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn vec3_transform(math: Math<'_>, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    transformed(math, args, vector::transform3)
}

/// D3DXVec3TransformArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
pub fn vec3_transform_array(math: Math<'_>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Answer, Halt> {
    transform_each::<3, 4>(math, args, vector::transform3)
}

/// D3DXVec3TransformCoord。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換して w で割った点を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn vec3_transform_coord(math: Math<'_>, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    transformed(math, args, vector::coord3)
}

/// D3DXVec3TransformCoordArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点 (w で割る)を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
pub fn vec3_transform_coord_array(math: Math<'_>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Answer, Halt> {
    transform_each::<3, 3>(math, args, vector::coord3)
}

/// D3DXVec3TransformNormal。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した向きを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn vec3_transform_normal(math: Math<'_>, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    transformed(math, args, vector::normal3)
}

/// D3DXVec3TransformNormalArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの向きを一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
pub fn vec3_transform_normal_array(math: Math<'_>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Answer, Halt> {
    transform_each::<3, 3>(math, args, vector::normal3)
}

/// D3DXVec3Unproject。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外と、一つだけの行列が逆にできない使い方 ([`D3dx9Case::SingularUnproject`])、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`]) なら `End`。入力か答えに触れられなければ access violation
/// - 後: 画面の座標をビューポートと世界・視点・射影の行列で元の座標に戻して書き、答えの番地。NULL の行列とビューポートは無いものとする。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn vec3_unproject(math: Math<'_>, args: (Va, Va, Va, Va, Va, Va)) -> Result<Answer, Halt> {
    through_scene(math, args, projection::unproject)
}

/// D3DXVec4Normalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にしたベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn vec4_normalize(mut math: Math<'_>, (out, vector): (Va, Va)) -> Result<Answer, Halt> {
    let out = Target::new(out);
    let vector = out.read(&mut math.guest, vector)?;
    math.compute(out, |floats| vector::normalize4(floats.singles(vector)))
}

/// D3DXVec4Transform と D3DXPlaneTransform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換したベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn vec4_transform(math: Math<'_>, args: (Va, Va, Va)) -> Result<Answer, Halt> {
    transformed(math, args, vector::transform4)
}

/// D3DXVec4TransformArray と D3DXPlaneTransformArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとのベクトルを一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
pub fn vec4_transform_array(math: Math<'_>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Answer, Halt> {
    transform_each::<4, 4>(math, args, vector::transform4)
}
