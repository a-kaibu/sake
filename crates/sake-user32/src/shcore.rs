//! shcore のプロセスの DPI の意識。user32 の意識の状態を使うので、shcore の二つ目の葉の DLL としてここに定める。処理は
//! [`sake_user32_core::dpi::calls`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::Api;
use sake::win::args::Handle;
use sake::win::ctx::Ctx;
use sake::win::step::{Guest, concluded};
use sake_kernel32::whom::is_process;
use sake_user32_core::dpi::calls::{self, Aware, Report};
use sake_user32_core::dpi::manifest;

use crate::User;
use crate::dpi::awareness;

sake::win::leaf::leaf!(Shcore);

/// この葉の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// 意識の関数。
static APIS: [Api; 2] = [
    row!(Shcore, "SetProcessDpiAwareness", step(awareness) Aware<calls::SetAwareness>),
    row!(Shcore, "GetProcessDpiAwareness", portable get_process_dpi_awareness),
];

/// `GetProcessDpiAwareness`。manifest の意識をまだ読んでいなければ先に読む。
fn get_process_dpi_awareness(ctx: &mut Ctx<'_, '_, User>, (process, out): (Handle, Va)) -> Result<Reply, End> {
    const API: &str = "GetProcessDpiAwareness";
    if ctx.dll().dpi.unread() {
        let declared = match sake_kernel32::manifest::manifest(&mut ctx.base())? {
            Some(found) => match manifest::declared(&found.text) {
                Ok(declared) => declared,
                Err(halt) => return concluded(ctx, API, Err(halt)),
            },
            None => None,
        };
        ctx.dll_mut().dpi.declare(declared);
    }
    let level = awareness(ctx).process_level();
    let known = is_process(&ctx.base(), process.0);
    let caller = ctx.process();
    let (_, _, _, env) = ctx.layers();
    let outcome = calls::get_awareness(Report { guest: Guest::new(env, caller), process: known, level }, (process, out));
    concluded(ctx, API, outcome)
}
