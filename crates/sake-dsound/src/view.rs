//! 装置の純粋な形の方法が借りる状態。

use sake_dsound_core::device::Devices;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;

use super::Dsound;

/// 装置の方法の借りる状態。
pub(crate) fn devices<'a>(ctx: &'a mut Ctx<'_, '_, Dsound>) -> Devices<'a> {
    let process = ctx.process();
    let (dsound, _, env) = ctx.parts();
    Devices { guest: Guest::new(env, process), objects: &mut dsound.objects }
}
