//! 行列の積み重ねの一番上を変える方法。

use super::*;

/// 今の行列に、`given` が作る行列を `side` の側から掛ける。
///
/// # 契約
/// - 拒む: スタックでないポインタか、隠していない浮動小数点の例外なら `End`。行列を読み書きできなければ access violation
/// - 後: 今の行列を掛けた答えにして S_OK @test(sake::guests d3dxstack::the_default_host_matches_windows)
#[flux_rs::spec(fn<F>(&mut Ctx<D3dx9>, &str, ComObject, Side, F) -> Result<Reply, End>)]
pub(super) fn apply<F: FnOnce(Floats) -> Matrix>(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, this: ComObject, side: Side, given: F) -> Result<Reply, End> {
    let stack = found(ctx, api, this)?;
    let at = stack.entry(stack.depth)?;
    let top = guest!(ctx.read_or_raise::<[u32; 16]>(at));
    let floats = needs::floats(ctx, api)?;
    let product = rules::composed(&matrix::read(floats, top), &given(floats), side);
    guest!(store(ctx, at, matrix::flat(product)));
    Ok(Reply::Return(S_OK))
}

/// MultMatrix と MultMatrixLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: `from` の行列を `side` の側から掛けた @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`apply`] と同じ
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &str, (ComObject, Va), Side) -> Result<Reply, End>)]
pub(super) fn multiply_by(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, (this, from): (ComObject, Va), side: Side) -> Result<Reply, End> {
    found(ctx, api, this)?;
    let given = guest!(ctx.read_or_raise::<[u32; 16]>(from));
    apply(ctx, api, this, side, |floats| matrix::read(floats, given))
}

/// ID3DXMatrixStack::MultMatrix。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × `from` @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`apply`] と同じ
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn mult_matrix(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, Va)) -> Result<Reply, End> {
    multiply_by(ctx, "ID3DXMatrixStack::MultMatrix", args, Side::After)
}

/// ID3DXMatrixStack::MultMatrixLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: `from` × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`apply`] と同じ
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn mult_matrix_local(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, Va)) -> Result<Reply, End> {
    multiply_by(ctx, "ID3DXMatrixStack::MultMatrixLocal", args, Side::Local)
}

/// RotateAxis と RotateAxisLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 軸 `axis` の回りの回転を `side` の側から掛けた @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`apply`] と同じ
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &str, (ComObject, Va, SingleBits), Side) -> Result<Reply, End>)]
pub(super) fn rotate_about(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, (this, axis, angle): (ComObject, Va, SingleBits), side: Side) -> Result<Reply, End> {
    found(ctx, api, this)?;
    let axis = guest!(ctx.read_or_raise::<[u32; 3]>(axis));
    apply(ctx, api, this, side, |floats| rotation::rotation_axis(floats, floats.singles(axis), floats.single(angle.0)))
}

/// ID3DXMatrixStack::RotateAxis。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × 軸の回りの回転 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`apply`] と同じ
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, SingleBits)) -> Result<Reply, End>)]
pub(super) fn rotate_axis(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, Va, SingleBits)) -> Result<Reply, End> {
    rotate_about(ctx, "ID3DXMatrixStack::RotateAxis", args, Side::After)
}

/// ID3DXMatrixStack::RotateAxisLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 軸の回りの回転 × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`apply`] と同じ
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, SingleBits)) -> Result<Reply, End>)]
pub(super) fn rotate_axis_local(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, Va, SingleBits)) -> Result<Reply, End> {
    rotate_about(ctx, "ID3DXMatrixStack::RotateAxisLocal", args, Side::Local)
}

/// RotateYawPitchRoll と RotateYawPitchRollLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: ヨー・ピッチ・ロールの回転を `side` の側から掛けた @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`apply`] と同じ
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &str, (ComObject, SingleBits, SingleBits, SingleBits), Side) -> Result<Reply, End>)]
pub(super) fn turn_by(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, (this, yaw, pitch, roll): (ComObject, SingleBits, SingleBits, SingleBits), side: Side) -> Result<Reply, End> {
    apply(ctx, api, this, side, |floats| {
        let [yaw, pitch, roll] = floats.singles([yaw.0, pitch.0, roll.0]);
        rotation::rotation_quaternion(floats, rotation::quaternion_yaw_pitch_roll(yaw.copied(), pitch.copied(), roll.copied()))
    })
}

/// ID3DXMatrixStack::RotateYawPitchRoll。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × 回転 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`apply`] と同じ
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn rotate_yaw_pitch_roll(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    turn_by(ctx, "ID3DXMatrixStack::RotateYawPitchRoll", args, Side::After)
}

/// ID3DXMatrixStack::RotateYawPitchRollLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 回転 × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`apply`] と同じ
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn rotate_yaw_pitch_roll_local(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    turn_by(ctx, "ID3DXMatrixStack::RotateYawPitchRollLocal", args, Side::Local)
}

/// 三つの値で作る行列 (拡大か平行移動) を掛ける。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: `made` の行列を `side` の側から掛けた @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`apply`] と同じ
#[flux_rs::spec(fn<F>(&mut Ctx<D3dx9>, &str, (ComObject, SingleBits, SingleBits, SingleBits), Side, F) -> Result<Reply, End>)]
pub(super) fn by_three<F>(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, (this, x, y, z): (ComObject, SingleBits, SingleBits, SingleBits), side: Side, made: F) -> Result<Reply, End>
where
    F: FnOnce(Floats, sake_float::Single, sake_float::Single, sake_float::Single) -> Matrix,
{
    apply(ctx, api, this, side, |floats| made(floats, floats.single(x.0), floats.single(y.0), floats.single(z.0)))
}

/// ID3DXMatrixStack::Scale。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × 拡大 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`apply`] と同じ
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn scale(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    by_three(ctx, "ID3DXMatrixStack::Scale", args, Side::After, matrix::scaling)
}

/// ID3DXMatrixStack::ScaleLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 拡大 × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`apply`] と同じ
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn scale_local(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    by_three(ctx, "ID3DXMatrixStack::ScaleLocal", args, Side::Local, matrix::scaling)
}

/// ID3DXMatrixStack::Translate。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × 平行移動 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`apply`] と同じ
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn translate(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    by_three(ctx, "ID3DXMatrixStack::Translate", args, Side::After, matrix::translation)
}

/// ID3DXMatrixStack::TranslateLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 平行移動 × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`apply`] と同じ
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(super) fn translate_local(ctx: &mut Ctx<'_, '_, D3dx9>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Reply, End> {
    by_three(ctx, "ID3DXMatrixStack::TranslateLocal", args, Side::Local, matrix::translation)
}
