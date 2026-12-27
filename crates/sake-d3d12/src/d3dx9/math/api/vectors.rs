//! ベクトル・平面・四元数・色の関数の処理。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{DataLength, SingleBits};
use crate::d3dx9::cases::D3dx9Case;
use sake::win::ctx::Ctx;
use crate::d3dx9::{D3dx9, needs};

pub use sake_float::{Floats, Single};
pub use sake::win::float::thread;
use sake_d3dx9_core::matrix;
use sake_d3dx9_core::plane;
use sake_d3dx9_core::projection::{self, Irreversible, Placed, Viewport, ViewportWords};
use sake_d3dx9_core::rotation;
use super::super::target::Target;
use sake_d3dx9_core::vector::{self, Route};
use super::{answer, compute, guest, transform_each};

mod planes;

pub(in crate::d3dx9::math::api) use planes::*;

/// D3DXVec2Normalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にしたベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec2_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec2Normalize", out);
    let vector = guest!(out.read(ctx, vector));
    compute(ctx, out, |floats| vector::normalize2(floats, floats.singles(vector)))
}

/// D3DXVec2Transform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した点の四成分を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec2_transform(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec2Transform", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::transform2(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec2TransformArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vec2_transform_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<2, 4>(ctx, "D3DXVec2TransformArray", args, vector::transform2)
}

/// D3DXVec2TransformCoord。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換して w で割った点を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec2_transform_coord(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec2TransformCoord", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::coord2(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec2TransformCoordArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点 (w で割る)を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vec2_transform_coord_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<2, 2>(ctx, "D3DXVec2TransformCoordArray", args, vector::coord2)
}

/// D3DXVec2TransformNormal。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した向きを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec2_transform_normal(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec2TransformNormal", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::normal2(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec2TransformNormalArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの向きを一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vec2_transform_normal_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<2, 2>(ctx, "D3DXVec2TransformNormalArray", args, vector::normal2)
}

/// D3DXVec3Normalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にしたベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec3_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec3Normalize", out);
    let vector = guest!(out.read(ctx, vector));
    compute(ctx, out, |floats| vector::normalize3(floats, floats.singles(vector)))
}

/// 点を射影するか戻す規則。
type ThroughScene = fn(Floats, [Single; 3], Option<Viewport>, [Option<Placed>; 3]) -> Result<[Single; 3], Irreversible>;

/// 画面 `viewport` と行列 (NULL なら無い) を読み、点を `rule` で写して書く。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、戻せない射影 ([`D3dx9Case::SingularUnproject`]) なら `End`
/// - 後: `rule` の答えの語を書き、答えは `out`。NULL の画面と行列は無いものとする @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &str, (Va, Va, Va, Va, Va, Va), ThroughScene) -> Result<Reply, End>)]
pub(super) fn through_scene(
    ctx: &mut Ctx<'_, '_, D3dx9>,
    api: &'static str,
    (out, point, viewport, projection, view, world): (Va, Va, Va, Va, Va, Va),
    rule: ThroughScene,
) -> Result<Reply, End> {
    let out = Target::new(api, out);
    let [first, second, third] = [world, view, projection].map(Route::of);
    let (viewport, projection) = (guest!(out.read_alone_or_none(ctx, viewport)), guest!(out.read_or_none(ctx, projection)));
    let (view, world) = (guest!(out.read_or_none(ctx, view)), guest!(out.read_or_none(ctx, world)));
    let point = guest!(out.read(ctx, point));
    let floats = needs::floats(ctx, api)?;
    let matrices = [(world, first), (view, second), (projection, third)]
        .map(|(words, route)| words.map(|words| Placed { matrix: matrix::read(floats, words), route }));
    match rule(floats, floats.singles(point), viewport.map(|[left, top, width, height, near, far]| Viewport::read(floats, ViewportWords { left, top, width, height, near, far })), matrices) {
        Ok(moved) => answer(ctx, out, moved),
        Err(Irreversible) => Err(unsupported(api, D3dx9Case::SingularUnproject)),
    }
}

/// D3DXVec3Project。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 点を世界・視点・射影の行列で変換し、ビューポートの画面の座標にして書き、答えの番地。NULL の行列とビューポートは無いものとする。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec3_project(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    through_scene(ctx, "D3DXVec3Project", args, |floats, point, viewport, matrices| Ok(projection::project(floats, point, viewport, matrices)))
}

/// D3DXVec3Transform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した点の四成分を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec3_transform(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec3Transform", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::transform3(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec3TransformArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vec3_transform_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<3, 4>(ctx, "D3DXVec3TransformArray", args, vector::transform3)
}

/// D3DXVec3TransformCoord。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換して w で割った点を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec3_transform_coord(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec3TransformCoord", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::coord3(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec3TransformCoordArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの点 (w で割る)を一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vec3_transform_coord_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<3, 3>(ctx, "D3DXVec3TransformCoordArray", args, vector::coord3)
}

/// D3DXVec3TransformNormal。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換した向きを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec3_transform_normal(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec3TransformNormal", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::normal3(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec3TransformNormalArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとの向きを一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vec3_transform_normal_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<3, 3>(ctx, "D3DXVec3TransformNormalArray", args, vector::normal3)
}

/// D3DXVec3Unproject。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外と、一つだけの行列が逆にできない使い方 ([`D3dx9Case::SingularUnproject`])、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`]) なら `End`。入力か答えに触れられなければ access violation
/// - 後: 画面の座標をビューポートと世界・視点・射影の行列で元の座標に戻して書き、答えの番地。NULL の行列とビューポートは無いものとする。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec3_unproject(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    through_scene(ctx, "D3DXVec3Unproject", args, projection::unproject)
}

/// D3DXVec4Normalize。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 長さを 1 にしたベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec4_normalize(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector): (Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec4Normalize", out);
    let vector = guest!(out.read(ctx, vector));
    compute(ctx, out, |floats| vector::normalize4(floats.singles(vector)))
}

/// D3DXVec4Transform。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 行列で変換したベクトルを答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vec4_transform(ctx: &mut Ctx<'_, '_, D3dx9>, (out, vector, matrix): (Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new("D3DXVec4Transform", out);
    let route = Route::of(matrix);
    let vector = guest!(out.read(ctx, vector));
    let matrix = guest!(out.read(ctx, matrix));
    compute(ctx, out, |floats| vector::transform4(floats.singles(vector), &matrix::read(floats, matrix), route))
}

/// D3DXVec4TransformArray。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 入力の幅ごとのベクトルを一つずつ変換して答えの幅ごとに書き、答えの番地。要素の間のバイトと最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の要素を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vec4_transform_array(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, DataLength, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    transform_each::<4, 4>(ctx, "D3DXVec4TransformArray", args, vector::transform4)
}
