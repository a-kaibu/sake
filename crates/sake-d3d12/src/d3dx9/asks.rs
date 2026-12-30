//! d3dx9 の COM の物の処理の頼み ([`Need`]) の運び方。区画とヒープのブロックを取り、ゲストの関数を呼ぶ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d3dx9_core::calls::{Face, Need};
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_winapi::invoke::{Invoke, Returned};

use super::{D3dx9, needs, reading};
use super::constants::ID3DXCONSTANTTABLE;
use super::math::api::stack::ID3DXMATRIXSTACK;

impl Carry<D3dx9> for Need {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3dx9>, keep: Keep<N>) -> Result<Carried<Returned, N>, End> {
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
            Need::Call(invoke) => return invoke.carry(ctx, keep),
            Need::Report(reporting) => return reporting.carry(ctx, keep),
            Need::Blob(size) => needs::new_buffer(ctx, size)?.absent(Absent::Declined, 0),
            Need::Fill { out, bytes } => {
                if let Err(reply) = needs::put_buffer(ctx, out, &bytes)? {
                    return Ok(Carried::Later(reply));
                }
                0
            }
            Need::Note(error) => {
                ctx.set_last_error(error)?;
                0
            }
            Need::Read(text) => return reading::read(ctx, text, keep),
            Need::Resource { module, name } => {
                let found = reading::look_up(ctx, keep.api(), module, name)?;
                return Ok(Carried::Now(found, keep));
            }
        };
        Ok(Carried::Now(Returned { value: reply, blocks: Vec::new() }, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Returned, End> {
        <Invoke as Carry<D3dx9>>::received(arrived)
    }
}
