//! 行列の積み重ねの一番上を変える方法。

use sake_float::{Floats, Single};
use sake_winapi::args::{ComObject, SingleBits};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{S_OK, Stacked};
use crate::calls::read_words;
use crate::matrix::{self, Matrix};
use crate::rotation;
use crate::stack::{self as rules, Side};

/// 今の行列に、`given` が作る行列を `side` の側から掛ける。
///
/// # 契約
/// - 拒む: スタックでないポインタか、隠していない浮動小数点の例外なら `End`。行列を読み書きできなければ access violation
/// - 後: 今の行列を掛けた答えにして S_OK @test(sake::guests d3dxstack::the_default_host_matches_windows)
fn apply<F: FnOnce(Floats) -> Matrix>(mut state: Stacked<'_>, this: ComObject, side: Side, given: F) -> Result<Answer, Halt> {
    let stack = state.stacks.found(this)?;
    let at = stack.entry(stack.depth)?;
    let top = read_words(&mut state.math.guest, at)?;
    let floats = state.math.floats()?;
    let product = rules::composed(&matrix::read(floats, top), &given(floats), side);
    state.math.store(at, matrix::flat(product))?;
    Ok(Answer::new(S_OK))
}

/// MultMatrix と MultMatrixLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: `from` の行列を `side` の側から掛けた @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる state — [`apply`] と同じ
fn multiply_by(mut state: Stacked<'_>, (this, from): (ComObject, Va), side: Side) -> Result<Answer, Halt> {
    state.stacks.found(this)?;
    let given = read_words(&mut state.math.guest, from)?;
    apply(state, this, side, |floats| matrix::read(floats, given))
}

/// ID3DXMatrixStack::MultMatrix。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × `from` @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる state — [`apply`] と同じ
pub fn mult_matrix(state: Stacked<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    multiply_by(state, args, Side::After)
}

/// ID3DXMatrixStack::MultMatrixLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: `from` × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる state — [`apply`] と同じ
pub fn mult_matrix_local(state: Stacked<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    multiply_by(state, args, Side::Local)
}

/// RotateAxis と RotateAxisLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 軸 `axis` の回りの回転を `side` の側から掛けた @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる state — [`apply`] と同じ
fn rotate_about(mut state: Stacked<'_>, (this, axis, angle): (ComObject, Va, SingleBits), side: Side) -> Result<Answer, Halt> {
    state.stacks.found(this)?;
    let axis = read_words(&mut state.math.guest, axis)?;
    apply(state, this, side, |floats| rotation::rotation_axis(floats, floats.singles(axis), floats.single(angle.0)))
}

/// ID3DXMatrixStack::RotateAxis。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × 軸の回りの回転 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる state — [`apply`] と同じ
pub fn rotate_axis(state: Stacked<'_>, args: (ComObject, Va, SingleBits)) -> Result<Answer, Halt> {
    rotate_about(state, args, Side::After)
}

/// ID3DXMatrixStack::RotateAxisLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 軸の回りの回転 × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる state — [`apply`] と同じ
pub fn rotate_axis_local(state: Stacked<'_>, args: (ComObject, Va, SingleBits)) -> Result<Answer, Halt> {
    rotate_about(state, args, Side::Local)
}

/// RotateYawPitchRoll と RotateYawPitchRollLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: ヨー・ピッチ・ロールの回転を `side` の側から掛けた @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる state — [`apply`] と同じ
fn turn_by(state: Stacked<'_>, (this, yaw, pitch, roll): (ComObject, SingleBits, SingleBits, SingleBits), side: Side) -> Result<Answer, Halt> {
    apply(state, this, side, |floats| {
        let [yaw, pitch, roll] = floats.singles([yaw.0, pitch.0, roll.0]);
        rotation::rotation_quaternion(floats, rotation::quaternion_yaw_pitch_roll(yaw.copied(), pitch.copied(), roll.copied()))
    })
}

/// ID3DXMatrixStack::RotateYawPitchRoll。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × 回転 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる state — [`apply`] と同じ
pub fn rotate_yaw_pitch_roll(state: Stacked<'_>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    turn_by(state, args, Side::After)
}

/// ID3DXMatrixStack::RotateYawPitchRollLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 回転 × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる state — [`apply`] と同じ
pub fn rotate_yaw_pitch_roll_local(state: Stacked<'_>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    turn_by(state, args, Side::Local)
}

/// 三つの値で作る行列 (拡大か平行移動) を掛ける。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: `made` の行列を `side` の側から掛けた @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる state — [`apply`] と同じ
fn by_three<F>(state: Stacked<'_>, (this, x, y, z): (ComObject, SingleBits, SingleBits, SingleBits), side: Side, made: F) -> Result<Answer, Halt>
where
    F: FnOnce(Floats, Single, Single, Single) -> Matrix,
{
    apply(state, this, side, |floats| made(floats, floats.single(x.0), floats.single(y.0), floats.single(z.0)))
}

/// ID3DXMatrixStack::Scale。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × 拡大 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる state — [`apply`] と同じ
pub fn scale(state: Stacked<'_>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    by_three(state, args, Side::After, matrix::scaling)
}

/// ID3DXMatrixStack::ScaleLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 拡大 × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる state — [`apply`] と同じ
pub fn scale_local(state: Stacked<'_>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    by_three(state, args, Side::Local, matrix::scaling)
}

/// ID3DXMatrixStack::Translate。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 今の行列 × 平行移動 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる state — [`apply`] と同じ
pub fn translate(state: Stacked<'_>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    by_three(state, args, Side::After, matrix::translation)
}

/// ID3DXMatrixStack::TranslateLocal。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 平行移動 × 今の行列 @test(sake::guests d3dxstack::the_default_host_matches_windows)
/// - 失敗: 変えうる state — [`apply`] と同じ
pub fn translate_local(state: Stacked<'_>, args: (ComObject, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    by_three(state, args, Side::Local, matrix::translation)
}
