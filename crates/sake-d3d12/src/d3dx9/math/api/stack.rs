//! ID3DXMatrixStack の仮想関数の表と、区画とブロックの取り方。処理は [`sake_d3dx9_core::calls`] にある。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::float::thread;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d3dx9_core::calls::{CreateStack, Math, Need, Push, Release, Stacked, query_interface, add_ref, pop, load_identity, load_matrix, mult_matrix, mult_matrix_local, rotate_axis, rotate_axis_local, rotate_yaw_pitch_roll, rotate_yaw_pitch_roll_local, scale, scale_local, translate, translate_local, get_top};
use sake_save::Save;

use crate::d3dx9::D3dx9;

/// 仮想関数の並びは d3dx9math.h の宣言の順。
pub(in crate::d3dx9) static ID3DXMATRIXSTACK: Interface = Interface {
    module: sake::win::api::Dll::D3dx9,
    name: "ID3DXMatrixStack",
    slots: &[
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::QueryInterface", narrow pure(stacked) query_interface)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::AddRef", narrow pure(stacked) add_ref)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::Release", narrow step(stacked) Release)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::Pop", narrow pure(stacked) pop)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::Push", narrow step(stacked) Push)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::LoadIdentity", narrow pure(stacked) load_identity)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::LoadMatrix", narrow pure(stacked) load_matrix)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::MultMatrix", narrow pure(stacked) mult_matrix)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::MultMatrixLocal", narrow pure(stacked) mult_matrix_local)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::RotateAxis", narrow pure(stacked) rotate_axis)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::RotateAxisLocal", narrow pure(stacked) rotate_axis_local)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::RotateYawPitchRoll", narrow pure(stacked) rotate_yaw_pitch_roll)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::RotateYawPitchRollLocal", narrow pure(stacked) rotate_yaw_pitch_roll_local)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::Scale", narrow pure(stacked) scale)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::ScaleLocal", narrow pure(stacked) scale_local)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::Translate", narrow pure(stacked) translate)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::TranslateLocal", narrow pure(stacked) translate_local)),
        Slot::Api(api!(D3dx9, "ID3DXMatrixStack::GetTop", narrow pure(stacked) get_top)),
    ],
};

pub(in crate::d3dx9) static APIS: [Api; 1] = [api!(D3dx9, "D3DXCreateMatrixStack", narrow step(stacked) CreateStack)];

/// スタックの表と、呼んだスレッドの CPU の状態とゲストのメモリを貸す。
fn stacked<'a>(ctx: &'a mut Ctx<'_, '_, D3dx9>) -> Stacked<'a> {
    let (d3dx9, guest, cpu) = thread::with_memory(ctx);
    Stacked { math: Math { guest, cpu }, stacks: &mut d3dx9.stacks }
}

impl Carry<D3dx9> for Need {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3dx9>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let reply = match self {
            Need::Take(size) => ctx.heap_alloc(size)?.ok_or(End::Limit(kome::Resource::BackingBytes))?,
            Need::Return(block) => {
                ctx.heap_return(block, "ID3DXMatrixStack の行列のブロック")?;
                0
            }
            Need::Face => ctx.com_object(&ID3DXMATRIXSTACK)?,
            Need::Discard(face) => {
                ctx.free_com_object(face)?;
                0
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済むスタックの頼みに、後からの知らせが届いた"))
    }
}
