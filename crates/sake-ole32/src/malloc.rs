//! 作業の割り当て器の表の行と IMalloc のインターフェイス。処理は [`sake_ole32_core::malloc`]。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::ole32::Ole32;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;
use sake::win::step::{Arrived, Ask, Carried, Carry, Keep};
use sake_ole32_core::malloc::imalloc::{Alloc, DidAlloc, Free, GetSize, Realloc, heap_minimize, malloc_ref};
use sake_ole32_core::malloc::{CoGetMalloc, CoTaskMemAlloc, CoTaskMemFree, CoTaskMemRealloc};
use sake_save::Save;

use crate::needs::{guest, unit};

/// 割り当て器の関数。
pub static APIS: [Api; 4] = [
    api!(Ole32, "CoGetMalloc", narrow step(guest) CoGetMalloc<TheMalloc>),
    api!(Ole32, "CoTaskMemAlloc", step(unit) CoTaskMemAlloc),
    api!(Ole32, "CoTaskMemFree", step(unit) CoTaskMemFree),
    api!(Ole32, "CoTaskMemRealloc", step(unit) CoTaskMemRealloc),
];

/// IMalloc (objidl.h の宣言の順)。
pub static IMALLOC: Interface = Interface {
    module: sake::win::api::Dll::Ole32,
    name: "IMalloc",
    slots: &[
        Slot::Missing("IMalloc::QueryInterface"),
        Slot::Api(api!(Ole32, "IMalloc::AddRef", narrow pure(made) malloc_ref)),
        Slot::Api(api!(Ole32, "IMalloc::Release", narrow pure(made) malloc_ref)),
        Slot::Api(api!(Ole32, "IMalloc::Alloc", narrow step(made) Alloc)),
        Slot::Api(api!(Ole32, "IMalloc::Realloc", narrow step(made) Realloc)),
        Slot::Api(api!(Ole32, "IMalloc::Free", narrow step(made) Free)),
        Slot::Api(api!(Ole32, "IMalloc::GetSize", narrow step(made) GetSize)),
        Slot::Api(api!(Ole32, "IMalloc::DidAlloc", narrow step(made) DidAlloc)),
        Slot::Api(api!(Ole32, "IMalloc::HeapMinimize", narrow pure(made) heap_minimize)),
    ],
};

/// 覚えた IMalloc の番地。
fn made(ctx: &mut Ctx<'_, '_, Ole32>) -> Option<u32> {
    ctx.dll().malloc
}

/// プロセスにただ一つの IMalloc の番地 (無ければ作って覚える)。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: 前に作った IMalloc があればその番地、無ければ新しく作って覚えた番地 @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる (覚えるのは作った後)
#[flux_rs::spec(fn(&mut Ctx<Ole32>) -> Result<u32, End>)]
pub fn the_malloc(ctx: &mut Ctx<'_, '_, Ole32>) -> Result<u32, End> {
    if let Some(malloc) = ctx.dll().malloc {
        return Ok(malloc);
    }
    let malloc = ctx.com_object(&IMALLOC)?;
    ctx.dll_mut().malloc = Some(malloc);
    Ok(malloc)
}

/// プロセスにただ一つの IMalloc を頼む。
#[derive(Clone, Copy, Debug, Default)]
struct TheMalloc;

impl Ask for TheMalloc {
    type Reply = u32;
}

impl Carry<Ole32> for TheMalloc {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Ole32>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(the_malloc(ctx)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済む IMalloc の頼みに、後からの知らせが届いた"))
    }
}
