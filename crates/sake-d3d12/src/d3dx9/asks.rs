//! d3dx9 の COM の物の処理の頼み ([`Need`]) の運び方。区画とヒープのブロックを取り、ゲストの関数を呼ぶ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d3dx9_core::calls::{Face, Need};
use sake_save::Save;

use super::D3dx9;
use super::constants::ID3DXCONSTANTTABLE;
use super::math::api::stack::ID3DXMATRIXSTACK;

impl Carry<D3dx9> for Need {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3dx9>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let reply = match self {
            Need::Take(size) => ctx.heap_alloc(size)?.ok_or(End::Limit(kome::Resource::BackingBytes))?,
            Need::Return(block) => {
                ctx.heap_return(block, "d3dx9 の物のブロック")?;
                0
            }
            Need::Face(Face::MatrixStack) => ctx.com_object(&ID3DXMATRIXSTACK)?,
            Need::Face(Face::ConstantTable) => ctx.com_object(&ID3DXCONSTANTTABLE)?,
            Need::Discard(face) => {
                ctx.free_com_object(face)?;
                0
            }
            Need::Call(invoke) => {
                return Ok(match invoke.carry(ctx, keep)? {
                    Carried::Now(returned, keep) => Carried::Now(returned.value, keep),
                    Carried::Later(reply) => Carried::Later(reply),
                });
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        arrived.result()
    }
}
