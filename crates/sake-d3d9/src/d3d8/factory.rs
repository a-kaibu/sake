//! d3d8.dll の関数 (Direct3DCreate8) と、IDirect3D8 の方法に貸す状態。

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use core::fmt::Debug;

use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_d3d9_core::common::entry::NewFactory;
use sake_d3d9_core::d3d8::entry::Direct3dCreate8;
use sake_save::Save;
use sake_d3d9_core::d3d8::factory::Adapters;
use sake_user32::monitors::PRIMARY;

use super::adapter::TABLES;
use super::object::{Kind, new_object};
use super::device::display_mode;
use super::D3d8;

/// 実装している d3d8 の関数。
pub static APIS: [Api; 1] = [
    api!(D3d8, "Direct3DCreate8", narrow step(creating) Direct3dCreate8),
];

/// Direct3DCreate8 の借りる状態: 呼んだことがあるか。
pub(super) fn creating<'a>(ctx: &'a mut Ctx<'_, '_, D3d8>) -> &'a mut bool {
    &mut ctx.dll_mut().created
}

impl Carry<D3d8> for NewFactory {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d8>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(new_object(ctx, 1, None, Kind::Factory)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済む作る頼みに、後からの知らせが届いた"))
    }
}

/// アダプターの問いの方法 ([`sake_d3d9_core::d3d8::factory`]) の借りる状態。
pub(super) fn adapters<'a>(ctx: &'a mut Ctx<'_, '_, D3d8>) -> Adapters<'a, Kind> {
    let shown = display_mode(ctx);
    let process = ctx.process();
    let (d3d, _, _, env) = ctx.layers();
    Adapters { objects: &d3d.objects, tables: &TABLES, shown, monitor: PRIMARY, guest: Guest::new(env, process) }
}
