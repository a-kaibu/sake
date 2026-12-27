//! 視点と投影の行列の関数。

use super::*;

/// 視点の行列の二つの関数の処理。実機は視点の位置だけを、答えの行を書いた後で読み直す。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外と、視点の位置か始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`]) なら `End`。入力か答えに触れられなければ access violation
/// - 後: 向き `hand` の視点の行列を答えの場所へ書き、その番地 @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &str, Hand, (Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn look_at(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, hand: Hand, (out, eye, at, up): (Va, Va, Va, Va)) -> Result<Reply, End> {
    let out = Target::new(api, out);
    let eye = guest!(out.read_alone(ctx, eye));
    let at = guest!(out.read(ctx, at));
    let up = guest!(out.read(ctx, up));
    compute(ctx, out, |floats| matrix::flat(projection::look_at(floats, hand, floats.singles(eye), floats.singles(at), floats.singles(up))))
}

/// D3DXMatrixLookAtLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 左手系の視点の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn look_at_left(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, Va, Va, Va)) -> Result<Reply, End> {
    look_at(ctx, "D3DXMatrixLookAtLH", Hand::Left, args)
}

/// D3DXMatrixLookAtRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外か、始まりの違う入力が答えと重なる使い方 ([`D3dx9Case::OverlappedOut`])なら `End`。入力か答えに触れられなければ access violation
/// - 後: 右手系の視点の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxnear::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn look_at_right(ctx: &mut Ctx<'_, '_, D3dx9>, args: (Va, Va, Va, Va)) -> Result<Reply, End> {
    look_at(ctx, "D3DXMatrixLookAtRH", Hand::Right, args)
}

/// D3DXMatrixOrthoLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める左手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn parallel_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, width, height, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixOrthoLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::parallel_sized(floats, Hand::Left, [floats.single(width.0), floats.single(height.0)], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixOrthoOffCenterLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める左手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn parallel_off_center_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, left, right, bottom, top, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixOrthoOffCenterLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::parallel_sides(floats, Hand::Left, [Span { low: floats.single(left.0), high: floats.single(right.0) }, Span { low: floats.single(bottom.0), high: floats.single(top.0) }], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixOrthoOffCenterRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める右手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn parallel_off_center_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, left, right, bottom, top, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixOrthoOffCenterRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::parallel_sides(floats, Hand::Right, [Span { low: floats.single(left.0), high: floats.single(right.0) }, Span { low: floats.single(bottom.0), high: floats.single(top.0) }], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixOrthoRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める右手系の平行な射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn parallel_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, width, height, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixOrthoRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::parallel_sized(floats, Hand::Right, [floats.single(width.0), floats.single(height.0)], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveFovLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 縦の視野の角と比で決める左手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn perspective_fov_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, fov, aspect, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveFovLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_fov(floats, Hand::Left, floats.single(fov.0), floats.single(aspect.0), Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveFovRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 縦の視野の角と比で決める右手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn perspective_fov_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, fov, aspect, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveFovRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_fov(floats, Hand::Right, floats.single(fov.0), floats.single(aspect.0), Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める左手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn perspective_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, width, height, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_sized(floats, Hand::Left, [floats.single(width.0), floats.single(height.0)], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveOffCenterLH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める左手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn perspective_off_center_left(ctx: &mut Ctx<'_, '_, D3dx9>, (out, left, right, bottom, top, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveOffCenterLH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_sides(floats, Hand::Left, [Span { low: floats.single(left.0), high: floats.single(right.0) }, Span { low: floats.single(bottom.0), high: floats.single(top.0) }], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveOffCenterRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 四辺で決める右手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn perspective_off_center_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, left, right, bottom, top, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveOffCenterRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_sides(floats, Hand::Right, [Span { low: floats.single(left.0), high: floats.single(right.0) }, Span { low: floats.single(bottom.0), high: floats.single(top.0) }], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}

/// D3DXMatrixPerspectiveRH。
///
/// # 契約
/// - 拒む: 隠していない浮動小数点の例外なら `End`。答えに書けなければ access violation
/// - 後: 幅と高さで決める右手系の透視の射影の行列を答えの場所へ書き、その番地。最後のエラーは変えない @test(sake::guests dxmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(in crate::d3dx9::math::api) fn perspective_right(ctx: &mut Ctx<'_, '_, D3dx9>, (out, width, height, near, far): (Va, SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    let out = Target::new("D3DXMatrixPerspectiveRH", out);
    compute(ctx, out, |floats| matrix::flat(projection::perspective_sized(floats, Hand::Right, [floats.single(width.0), floats.single(height.0)], Depth { near: floats.single(near.0), far: floats.single(far.0) })))
}
