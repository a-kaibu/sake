//! ヒープへの頼み ([`Heap`]) の運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_shlwapi_core::heap::Heap;

use super::Shlwapi;

impl Carry<Shlwapi> for Heap {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Shlwapi>, keep: Keep<N>) -> Result<Carried<Option<u32>, N>, End> {
        let done = served(ctx, self)?;
        Ok(Carried::Now(done, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<u32>, End> {
        Err(state("その場で済む頼みに、戻りが届いた"))
    }
}

/// ヒープへの頼み `wanted` を済ませる。
pub(super) fn served(ctx: &mut Ctx<'_, '_, Shlwapi>, wanted: Heap) -> Result<Option<u32>, End> {
    Ok(match wanted {
        Heap::Block(size) => ctx.heap_alloc(size)?,
        Heap::Zeroed(size) => ctx.heap_alloc_zeroed(size)?,
        Heap::Free(block) => ctx.heap_free(block).then_some(block),
        Heap::Return(block) => {
            ctx.heap_return(block, "shlwapi の持つブロック")?;
            Some(block)
        }
    })
}
