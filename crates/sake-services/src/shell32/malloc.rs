//! シェルの割り当て器 (shell32 の `SHGetMalloc`)。
//!
//! Windows 実機 (guest/shmalloc.golden) で測った: S_OK で、ole32 の CoGetMalloc(1) と同じ一つの IMalloc を書く。最後の
//! エラーは変えない。処理は [`sake_ole32_core::malloc::GetMalloc`]、IMalloc の各関数は ole32 の [`sake_ole32::malloc`]。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Ask, Carried, Carry, Keep};
use sake_ole32_core::malloc::{GetMalloc, ShGet};
use sake_save::Save;

use crate::shell32::{Shell32, needs};

/// シェルの割り当て器の関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "SHGetMalloc", step(needs::guest) GetMalloc<TheMalloc, ShGet>, loads ShellMalloc),
];

/// プロセスにただ一つの IMalloc を頼む。
#[derive(Clone, Copy, Debug, Default)]
struct TheMalloc;

impl Ask for TheMalloc {
    type Reply = u32;
}

impl Carry<Shell32> for TheMalloc {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Shell32>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(needs::the_malloc(ctx)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済む IMalloc の頼みに、後からの知らせが届いた"))
    }
}
