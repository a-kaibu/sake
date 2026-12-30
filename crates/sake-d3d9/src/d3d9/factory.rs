//! d3d9.dll の関数 (Direct3DCreate9) と、IDirect3D9 の方法に貸す状態。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_d3d9_core::common::entry::NewFactory;
use sake_d3d9_core::d3d9::entry::{Direct3dCreate9, Seen};
use sake_d3d9_core::d3d9::factory::Adapters;
use sake_save::Save;
use sake_user32::monitors::PRIMARY;

use super::D3d9;
use super::adapter::TABLES;
use super::object::{Kind, new_object};

/// 実装している d3d9 の関数。
pub static APIS: [Api; 1] = [
    api!(D3d9, "Direct3DCreate9", narrow step(creating) Direct3dCreate9),
];

/// Direct3DCreate9 の借りる状態: 版を受けたことと拒んだことがあるか。
pub(super) fn creating<'a>(ctx: &'a mut Ctx<'_, '_, D3d9>) -> Seen<'a> {
    let d3d = ctx.dll_mut();
    Seen { accepted: &mut d3d.accepted, refused: &mut d3d.refused }
}

impl Carry<D3d9> for NewFactory {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d9>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(new_object(ctx, 1, Kind::Factory)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済む作る頼みに、後からの知らせが届いた"))
    }
}

/// アダプターの問いの方法 ([`sake_d3d9_core::d3d9::factory`]) の借りる状態。
pub(super) fn adapters<'a>(ctx: &'a mut Ctx<'_, '_, D3d9>) -> Adapters<'a> {
    let process = ctx.process();
    let (d3d, _, _, env) = ctx.layers();
    Adapters { objects: &d3d.objects, tables: &TABLES, monitor: PRIMARY, guest: Guest::new(env, process) }
}
