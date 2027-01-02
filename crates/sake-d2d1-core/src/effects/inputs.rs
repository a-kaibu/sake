//! ID2D1Effect の入力の数と入力の取り出し (guest/d2dinputs.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Capacity, ComObject, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::Effect;
use crate::cases::D2d1Case;
use crate::drawing::{given, refused};
use crate::release::Swapping;

/// 引数が不正なときの HRESULT。
const INVALID_ARGUMENT: u32 = 0x8007_0057;

impl Effect {
    /// 作ったときの入力の数。
    ///
    /// # 契約
    /// - 後: Flood とノイズは 0、Composite、算術合成、Blend は 2、他は 1 @test(sake_d2d1_core::release::rebinding::tests::counts_follow_the_slots) @test(sake::guests d2dinputs::the_default_host_matches_windows)
    #[must_use]
    pub const fn input_count(&self) -> u32 {
        match self {
            Effect::Flood(_) | Effect::Noise(_) => 0,
            Effect::Composite { .. } | Effect::Arithmetic { .. } | Effect::Blend { .. } => 2,
            Effect::ColorMatrix { .. } | Effect::Crop { .. } | Effect::Affine { .. } | Effect::Scale { .. } | Effect::Atlas { .. } | Effect::Tone { .. } | Effect::Transfer { .. } | Effect::Spread { .. } | Effect::Neighbor { .. } => 1,
        }
    }
}

fn held(swapping: &mut Swapping<'_>, this: ComObject) -> Result<Effect, Halt> {
    swapping.objects.effect(this.0).copied().ok_or_else(|| refused(D2d1Case::NotObject))
}

/// ID2D1Effect::GetInputCount。
///
/// # 契約
/// - 拒む: エフェクトでない物
/// - 後: 入力の数を答える @test(sake_d2d1_core::release::rebinding::tests::counts_follow_the_slots) @test(sake::guests d2dinputs::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合。
pub fn get_input_count(mut swapping: Swapping<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(held(&mut swapping, this)?.input_count()))
}

/// ID2D1Effect::SetInputCount。数を変えられるのは Composite だけで、sake は二つの入力を持つ。
///
/// # 契約
/// - 拒む: エフェクトでないか、Composite を 2 でない正の数にする呼び方
/// - 後: 今の数は S_OK、他は E_INVALIDARG @test(sake_d2d1_core::release::rebinding::tests::only_the_current_count_is_kept) @test(sake::guests d2dinputs::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合。
pub fn set_input_count(mut swapping: Swapping<'_>, (this, count): (ComObject, Capacity)) -> Result<Answer, Halt> {
    let effect = held(&mut swapping, this)?;
    if count.0 == effect.input_count() {
        Ok(Answer::new(0))
    } else if count.0 != 0 && matches!(effect, Effect::Composite { .. }) {
        Err(refused(D2d1Case::UnmeasuredEffect))
    } else {
        Ok(Answer::new(INVALID_ARGUMENT))
    }
}

/// ID2D1Effect::GetInput。
///
/// # 契約
/// - 拒む: エフェクトでないか、NULL の出力先
/// - 後: 番号の入力のポインタ (無ければ NULL) を書き、あれば参照を一つ増やす @test(sake_d2d1_core::release::rebinding::tests::the_input_is_given_with_a_reference) @test(sake::guests d2dinputs::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒む場合と、書けないメモリ。
pub fn get_input(mut swapping: Swapping<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    given(&[out])?;
    let mut effect = held(&mut swapping, this)?;
    let address = effect.slot(index.0).copied().filter(|input| *input != 0);
    if let Some(address) = address {
        swapping.objects.add_ref(address)?;
    }
    swapping.guest.write(out, &address.absent(Absent::Empty, 0).to_le_bytes())?;
    Ok(Answer::new(0))
}
