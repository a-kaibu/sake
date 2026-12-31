//! 処理の関数の頼みの運び方: 区画とヒープのブロックを作る・消す、アダプターの方法を呼ぶ。

use core::fmt::Debug;

use kome::Resource;
use sake::end::End;
use sake::win::args::ComObject;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::{Reply, state};
use sake_d3d12_core::calls::create::{Asked, Replied};
use sake_d3d12_core::calls::signature::NewBlob;
use sake_d3d12_core::calls::{Discard, Made, NewObject};
use sake_d3d12_core::object::FACES;
use sake_save::Save;

use super::D3d12;
use super::vtables::interface_of;
use crate::d3dcompiler::blob;

/// その場で済む頼みに、後からの知らせが届いた。
const fn late<R>() -> Result<R, End> {
    Err(state("その場で済む Direct3D 12 の頼みに、後からの知らせが届いた"))
}

/// 頼まれたブロックと、種類の全てのポインタの区画を作る。
fn make(ctx: &mut Ctx<'_, '_, D3d12>, NewObject { kind, block }: NewObject) -> Result<Made, End> {
    let block = if block == 0 { 0 } else { ctx.heap_alloc(block)?.ok_or(End::Limit(Resource::BackingBytes))? };
    let mut faces = [0; FACES];
    for (at, pointer) in faces.iter_mut().zip(kind.faces()) {
        *at = ctx.com_object(interface_of(pointer.face))?;
    }
    Ok(Made { faces, block })
}

impl Carry<D3d12> for NewObject {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d12>, keep: Keep<N>) -> Result<Carried<Made, N>, End> {
        Ok(Carried::Now(make(ctx, self)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Made, End> {
        late()
    }
}

impl Carry<D3d12> for Discard {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d12>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        if let Some(block) = self.0.block {
            ctx.heap_return(block, "根の署名の記述のブロック")?;
        }
        for at in self.0.faces {
            if at != 0 {
                ctx.free_com_object(at)?;
            }
        }
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        late()
    }
}

impl Carry<D3d12> for NewBlob {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d12>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(match blob::made(&mut ctx.beside(), &self.0)? {
            Ok(blob) => Carried::Now(blob, keep),
            Err(reply) => Carried::Later(reply),
        })
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        late()
    }
}

impl Carry<D3d12> for Asked {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d12>, keep: Keep<N>) -> Result<Carried<Replied, N>, End> {
        let (object, slot, blocks) = match self {
            Self::Call { object, slot, blocks } => (object, slot, blocks),
            Self::Make(object) => return Ok(Carried::Now(Replied::Made(make(ctx, object)?), keep)),
        };
        Ok(Carried::Later(match ctx.method_at(ComObject(object), slot)? {
            Ok(target) => {
                let args = core::iter::once(Arg::Value(object)).chain(blocks.into_iter().map(Arg::Block)).collect();
                Reply::Call(Callback { target, args, then: keep.then() })
            }
            Err(reply) => reply,
        }))
    }

    fn received(arrived: Arrived<'_>) -> Result<Replied, End> {
        match arrived {
            Arrived::Long(..) => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
            Arrived::Returned(result, contents) => Ok(Replied::Returned(result, contents.to_vec())),
            Arrived::Woken(_) => late(),
        }
    }
}
