//! ID3DXEffect の SetStateManager と GetStateManager、マネージャーの呼び出しの失敗 (guest/d3dxfxmanager.golden)。
//!
//! マネージャーがあると、パスの状態と定数は装置の代わりにマネージャーに渡る。状態のブロックと ValidateTechnique は装置を使う。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::block::call;
use super::objects::handed;
use super::script::Item;
use super::values::invalid;
use super::{Begun, Function, Screen};
use crate::effect::Effects;

/// BeginPass の呼び出しの成り行き。失敗した呼び出しがあっても残りは呼び、初めの失敗を答えて、パスは始まらない。
/// CommitChanges は失敗を答えない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Opening {
    /// BeginPass の途中でない。
    #[default]
    Closed,
    /// 失敗した呼び出しは無い。
    Accepted,
    /// 初めの失敗の答え。
    Rejected(u32),
}

impl Opening {
    /// マネージャーの呼び出しが `result` を答えた。
    ///
    /// @test(effect::tests::a_pass_answers_the_first_failure)
    #[must_use]
    pub const fn answered(self, result: u32) -> Self {
        match self {
            Self::Accepted if result.cast_signed() < 0 => Self::Rejected(result),
            Self::Closed | Self::Accepted | Self::Rejected(_) => self,
        }
    }
}

/// 呼ぶものが無くなった `address` の効果が、呼び出し元に返す答え (`answer` は失敗が無い時の答え)。
///
/// @test(effect::tests::a_pass_answers_the_first_failure)
pub fn concluded(effects: &mut Effects, object: ComObject, answer: u32) -> u32 {
    let Some(effect) = effects.each.get_mut(&object.0) else { return answer };
    match core::mem::take(&mut effect.run.opening) {
        Opening::Rejected(result) => {
            effect.run.pass = None;
            result
        }
        Opening::Closed | Opening::Accepted => answer,
    }
}

/// ID3DXEffect::SetStateManager。新しいものを AddRef してから、持っていたものを Release する。
#[derive(Debug)]
pub struct SetStateManager;

impl Function for SetStateManager {
    type Args = (ComObject, ComObject);

    fn begin(screen: &mut Screen<'_>, (this, manager): Self::Args) -> Result<Begun, Halt> {
        let effect = screen.effect(this)?;
        let held = core::mem::replace(&mut effect.manager, manager.0);
        let hold = (manager.0 != 0).then_some(Item::Hold(manager.0));
        let items = hold.into_iter().chain((held != 0).then_some(Item::Unhold(held))).collect();
        call(screen, this, items)
    }
}

/// ID3DXEffect::GetStateManager。
#[derive(Debug)]
pub struct GetStateManager;

impl Function for GetStateManager {
    type Args = (ComObject, Va);

    fn begin(screen: &mut Screen<'_>, (this, out): Self::Args) -> Result<Begun, Halt> {
        let manager = screen.effect(this)?.manager;
        if out.get() == 0 {
            return Ok(invalid());
        }
        handed(screen, this, out, manager)
    }
}
