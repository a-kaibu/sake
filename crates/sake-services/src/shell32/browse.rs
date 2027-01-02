//! `SHBrowseForFolderA`・`W` と、その箱の手続きの頼みの運び方。処理は [`sake_shell32_core::browse`]。

use core::fmt::Debug;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, Dll, api, unsupported};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::codepage::ansi;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep, ended};
use sake_save::Save;
use sake_shell32_core::browse::{Ask, Boxes, Browse, Export, Returns, Told};
use sake_winapi::args::{Ansi, Wide};
use sake_shell32_core::item::found::entries;
use sake_shell32_core::shell::heap_copy;
use sake_winapi::step::Halt;

use crate::shell32::Shell32;
use crate::shell32::calls::lent;
use crate::shell32::cases::Shell32Case;
use crate::shell32::needs::word;

const API: &str = "SHBrowseForFolderA";
/// 箱を開く関数。
pub static APIS: [Api; 2] = [
    api!(Shell32, "SHBrowseForFolderA", step(boxes) Browse::<Ansi>),
    api!(Shell32, "SHBrowseForFolderW", step(boxes) Browse::<Wide>),
];

/// 手続きの借りるもの。
pub(super) fn boxes<'a>(ctx: &'a mut Ctx<'_, '_, Shell32>) -> Boxes<'a> {
    let process = ctx.process();
    let word = word(ctx);
    let (shell, _, env) = ctx.parts();
    Boxes { guest: Guest::new(env, process), open: &mut shell.boxes, word }
}

/// ブロックを返す。
fn give_back(ctx: &mut Ctx<'_, '_, Shell32>, free: Returns) -> Result<(), End> {
    for (block, what) in free {
        ctx.heap_return(block, what)?;
    }
    Ok(())
}

/// 頼みを運べない失敗。
fn refused(halt: Halt) -> End {
    ended(API, halt)
}

impl Carry<Shell32> for Ask {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Shell32>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        let reply = match self {
            Self::Call { free, export, args } => {
                give_back(ctx, free)?;
                let target = match export {
                    Export::ImageList => ctx.entry_address(Dll::Comctl32, export.name())?,
                    Export::LoadLibrary => ctx.whole().0.api_gate(Dll::Kernel32, export.name())?,
                    // 手続きの番地と dwInitParam を番地の幅で覚えるので、プログラムの幅の入口で呼ぶ。
                    Export::DialogBox => ctx.procedure_address(Dll::User32, export.name())?,
                    export @ (Export::CreateWindow | Export::Item | Export::Position | Export::Send | Export::SetText | Export::Enable | Export::SetLong | Export::Focus | Export::EndDialog) => ctx.whole().0.api_gate(Dll::User32, export.name())?,
                };
                let args = args.into_iter().map(|value| Arg::Pointer(u64::from(value))).collect();
                return Ok(Carried::Later(Reply::Call(Callback { target, args, then: keep.then() })));
            }
            Self::Callback { target, args } => {
                let args = args.into_iter().map(Arg::Pointer).collect();
                return Ok(Carried::Later(Reply::Call(Callback { target, args, then: keep.then() })));
            }
            Self::Allocate { free, bytes } => {
                give_back(ctx, free)?;
                Told::Value(heap_copy(&mut lent(ctx), &bytes).map_err(refused)?)
            }
            Self::Procedure => Told::Value(ctx.procedure_address(Dll::Sakeshell32, "BrowseDlgProc")?),
            Self::List(parts) => Told::Entries(entries(&mut lent(ctx), &parts).map_err(refused)?),
            Self::Ansi(units) => {
                let mut bytes = ansi(&units, ctx.core().code_page).ok_or(unsupported(API, Shell32Case::UnreadableExecuteText))?;
                bytes.push(0);
                Told::Value(heap_copy(&mut lent(ctx), &bytes).map_err(refused)?)
            }
            Self::Free(free) => {
                give_back(ctx, free)?;
                Told::Done
            }
            Self::Finish(free) => {
                give_back(ctx, free)?;
                ctx.set_last_error(WinError::SUCCESS)?;
                Told::Done
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        arrived.result().map(Told::Value)
    }
}
