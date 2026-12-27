//! 固定の計算の状態の方法 ([`sake_d3d9_core::d3d8::fixed`]) に貸す状態。

use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d3d9_core::d3d8::fixed::Devices;

use super::D3d8;
use super::object::Kind;

/// 固定の計算の状態の方法の借りる状態。
pub(super) fn fixing<'a>(ctx: &'a mut Ctx<'_, '_, D3d8>) -> Devices<'a, Kind> {
    let process = ctx.process();
    let (d3d, _, _, env) = ctx.layers();
    Devices { objects: &mut d3d.objects, guest: Guest::new(env, process) }
}
