//! 軸に沿った切り抜きを積んで降ろす方法。

use sake_vector::paint::Clip;
use sake_vector::queue::Step;
use sake_vector::real::Real;
use sake_vector::scene::WRONG_STATE;
use sake_winapi::args::{ComObject, EnumNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Place, Target};
use crate::cases::D2d1Case;
use crate::drawing::{given, refused, words};
use crate::state::{LAST_SMOOTHING, Modes};

#[cfg(test)]
mod tests;

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 描画先を番地で引く。
pub trait Targets {
    /// 番地 `at` の描画先。
    fn drawn(&mut self, at: u32) -> Option<&mut Target>;
}

/// 切り抜きの方法の借りる状態。
pub struct Clipping<'a> {
    /// 描画先。
    pub targets: &'a mut dyn Targets,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 番地 `this` の描画先。
fn target(targets: &mut dyn Targets, this: ComObject) -> Result<&mut Target, Halt> {
    targets.drawn(this.0).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// 描画の道具を使わない描く方法が、描けるか。描いている間でなければ描かない。
///
/// # 契約
/// - 拒む: 測っていない混ぜ方か長さの単位の描画先
/// - 後: 描いている間で描き先のある描画先なら `true`。装置の文脈に描き先が無ければ D2DERR_WRONG_STATE を覚える @test(sake_d2d1_core::canvases::clips::tests::clips_are_pushed_only_while_drawing) @test(sake::guests d2dbegin::the_default_host_matches_windows)
pub fn drawable(target: &mut Target) -> Result<bool, D2d1Case> {
    let ready = target.scene.draws(target.state.tags);
    if ready && target.place == Place::Context {
        target.scene.record(WRONG_STATE, target.state.tags);
        return Ok(false);
    }
    if ready && target.modes != Modes::PLAIN {
        return Err(D2d1Case::UnmeasuredModes);
    }
    Ok(ready)
}

/// ID2D1RenderTarget::PushAxisAlignedClip。
///
/// # 契約
/// - 拒む: 描画先でないか、NULL の長方形、測っていない変換
/// - 後: 変換した長方形を囲む切り抜きを積む。知らない滑らかさは E_INVALIDARG を覚えて積まない @test(sake_d2d1_core::canvases::clips::tests::clips_are_pushed_only_while_drawing) @test(sake::guests d2dbegin::the_default_host_matches_windows) @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub fn push_axis_aligned_clip(mut clipping: Clipping<'_>, (this, rect, mode): (ComObject, Va, EnumNumber)) -> Result<Answer, Halt> {
    given(&[rect])?;
    let rect = words::<4>(&mut clipping.guest, rect)?.map(Real::from_bits);
    let held = target(clipping.targets, this)?;
    if !drawable(held).map_err(refused)? {
        return Ok(Answer::new(0));
    }
    if mode.0 > LAST_SMOOTHING {
        held.record(E_INVALIDARG);
        return Ok(Answer::new(0));
    }
    let mut canvas = held.canvas();
    canvas.smooth = mode.0 == 0;
    let clip = Clip::new(&canvas, rect).map_err(|case| refused(D2d1Case::from(case)))?;
    held.scene.push();
    held.queue.add(Step::Push(clip));
    Ok(Answer::new(0))
}

/// ID2D1RenderTarget::PopAxisAlignedClip。
///
/// # 契約
/// - 拒む: 描画先でない、測っていない混ぜ方か長さの単位
/// - 後: 積んだ切り抜きがあれば降ろす @test(sake_d2d1_core::canvases::clips::tests::clips_are_pushed_only_while_drawing) @test(sake::guests d2dbegin::the_default_host_matches_windows)
pub fn pop_axis_aligned_clip(clipping: Clipping<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let held = target(clipping.targets, this)?;
    if drawable(held).map_err(refused)? && held.scene.pop(held.state.tags) {
        held.queue.add(Step::Pop);
    }
    Ok(Answer::new(0))
}
