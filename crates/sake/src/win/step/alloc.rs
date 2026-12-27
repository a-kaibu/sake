//! ヒープのブロックを取る頼み ([`Allocate`]) と放す頼み ([`Release`]) の運び方。その場で済む。

use core::fmt::Debug;

use sake_save::Save;
use sake_winapi::alloc::{Allocate, Release};

use super::{Arrived, Carried, Carry, Keep};
use crate::end::End;
use crate::win::ctx::{Ctx, DllState};
use crate::win::state;

impl<D: DllState> Carry<D> for Allocate {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Option<Vec<u32>>, N>, End> {
        let mut blocks = Vec::new();
        for size in self.0 {
            let Some(block) = ctx.heap_alloc_zeroed(size)? else {
                for taken in blocks {
                    if !ctx.heap_free(taken) {
                        return Err(state("取ったばかりのブロックを返せない"));
                    }
                }
                return Ok(Carried::Now(None, keep));
            };
            blocks.push(block);
        }
        Ok(Carried::Now(Some(blocks), keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<Vec<u32>>, End> {
        Err(state("その場で済むブロックの頼みに、後からの知らせが届いた"))
    }
}

impl<D: DllState> Carry<D> for Release {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<bool, N>, End> {
        let freed = ctx.heap_free(self.block);
        Ok(Carried::Now(freed, keep))
    }

    fn received(_: Arrived<'_>) -> Result<bool, End> {
        Err(state("その場で済むブロックの頼みに、後からの知らせが届いた"))
    }
}
