//! ファイルを落とす `DragAcceptFiles`。処理は [`sake_shell32_core::dropfiles::calls`]、様式の知らせの列は user32 が送る。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_shell32_core::dropfiles::calls::{AcceptFiles, DragAcceptFiles, NoWindow};

use super::{Shell32, needs};

/// ファイルを落とす関数。
pub static APIS: [Api; 1] = [api!(Shell32, "DragAcceptFiles", step(nothing) DragAcceptFiles, loads ShellMalloc)];

/// 状態の要らない処理へ貸すもの。
const fn nothing(_: &mut Ctx<'_, '_, Shell32>) {}

impl Carry<Shell32> for AcceptFiles {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Shell32>, keep: Keep<N>) -> Result<Carried<NoWindow, N>, End> {
        Ok(match needs::accept_files(ctx, self)? {
            Some(reply) => Carried::Later(reply),
            None => Carried::Now(NoWindow, keep),
        })
    }

    fn received(_: Arrived<'_>) -> Result<NoWindow, End> {
        Err(state("その場で断るか列で終わる頼みに、済んだ知らせが届いた"))
    }
}
