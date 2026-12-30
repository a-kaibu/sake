//! 装置の細かい方法 ([`sake_d3d9_core::d3d8::misc`]) に貸す状態。

use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d3d9_core::common::beam::Refresh;
use sake_d3d9_core::d3d8::misc::Odds;

use super::D3d8;
use super::object::Kind;
use super::device::display_mode;

/// 装置の細かい方法の借りる状態。
pub(super) fn odds<'a>(ctx: &'a mut Ctx<'_, '_, D3d8>) -> Odds<'a, Kind> {
    let now = ctx.now().nanos();
    let refresh = Refresh(display_mode(ctx)[2]);
    let process = ctx.process();
    let (d3d, _, _, env) = ctx.layers();
    Odds { objects: &mut d3d.objects, now, refresh, guest: Guest::new(env, process) }
}
