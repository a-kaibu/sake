//! 大きさの決まった要素の動く配列 FDSA (序数 208 から 211) の表。処理は `sake_shlwapi_core::fdsa::calls` にある。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_shlwapi_core::fdsa::calls::{Destroy, Heap, InsertItem, fdsa_delete_item, fdsa_initialize};

use super::{Shlwapi, needs};

/// 動く配列の関数。
pub static APIS: [Api; 4] = [
    api!(Shlwapi, "FDSA_DeleteItem", narrow pure(needs::guest) fdsa_delete_item),
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "FDSA_Destroy", step(needs::guest) Destroy) },
    api!(Shlwapi, "FDSA_Initialize", narrow pure(needs::guest) fdsa_initialize),
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "FDSA_InsertItem", step(needs::guest) InsertItem) },
];

impl Carry<Shlwapi> for Heap {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Shlwapi>, keep: Keep<N>) -> Result<Carried<Option<u32>, N>, End> {
        let done = match self {
            Self::Alloc(size) => ctx.heap_alloc_zeroed(size)?,
            Self::Free(block) => ctx.heap_free(block).then_some(block),
        };
        Ok(Carried::Now(done, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<u32>, End> {
        Err(state("その場で済む頼みに、戻りが届いた"))
    }
}
