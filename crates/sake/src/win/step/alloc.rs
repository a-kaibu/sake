//! ヒープのブロックを取る頼み ([`Allocate`]) と放す頼み ([`Release`])、ページの領域を返す頼み ([`Unmap`]) の運び方。その場で済む。

use core::fmt::Debug;

use sake_save::Save;
use kome::Resource;
use crate::guest::PageLen;
use crate::win::kernel32::vm::Origin;
use sake_winapi::alloc::{Allocate, DibPages, Heap, Heaped, Mapping, Release, Unmap};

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

impl<D: DllState> Carry<D> for Unmap {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        for base in self.0 {
            ctx.free_pages(base)?;
        }
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む領域の頼みに、後からの知らせが届いた"))
    }
}

impl<D: DllState> Carry<D> for DibPages {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Mapping, N>, End> {
        let len = PageLen::covering(self.0).ok_or(End::Limit(Resource::BackingBytes))?;
        let base = ctx.pages(len, Origin::DibBits)?;
        Ok(Carried::Now(Mapping { base, len: len.get() }, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Mapping, End> {
        Err(state("その場で済む領域の頼みに、後からの知らせが届いた"))
    }
}

impl<D: DllState> Carry<D> for Heap {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Heaped, N>, End> {
        let done = match self {
            Self::Take(size) => Heaped::Block(ctx.heap_alloc(size)?),
            Self::Free(block) => Heaped::Freed(ctx.heap_free(block)),
            Self::Size(block) => Heaped::Size(ctx.heap_size(block)),
            Self::Resize { block, size } => {
                if ctx.heap_size(block).is_none() {
                    Heaped::Foreign
                } else {
                    Heaped::Block(ctx.heap_resize(sake_geom::Span { start: block, len: size })?)
                }
            }
        };
        Ok(Carried::Now(done, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Heaped, End> {
        Err(state("その場で済むヒープの頼みに、後からの知らせが届いた"))
    }
}
