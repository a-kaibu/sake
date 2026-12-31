//! `SHBrowseForFolderA`・`W` と、その箱の手続きの頼みの運び方。処理は [`sake_shell32_core::browse`]。

use core::fmt::Debug;

use sake::end::End;
use sake::host::{HostPath, fold_unit};
use sake::win::Reply;
use sake::win::api::{Api, Dll, api, unsupported};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::codepage::ansi;
use sake::win::kernel32::look::Kind;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_kernel32::shellfile::{child, children};
use sake_save::Save;
use sake_shell32_core::browse::{Ask, Boxes, Browse, Entry, Export, Returns, Target, Told};

use crate::shell32::Shell32;
use crate::shell32::cases::Shell32Case;
use crate::shell32::item::facts::facts_of;
use crate::shell32::itemlist::heap_copy;

const API: &str = "SHBrowseForFolderA";
/// 箱を開く関数。
pub static APIS: [Api; 2] = [
    api!(Shell32, "SHBrowseForFolderA", narrow step(boxes) Browse::<false>),
    api!(Shell32, "SHBrowseForFolderW", narrow step(boxes) Browse::<true>),
];

/// 手続きの借りるもの。
pub(super) fn boxes<'a>(ctx: &'a mut Ctx<'_, '_, Shell32>) -> Boxes<'a> {
    let process = ctx.process();
    let (shell, _, env) = ctx.parts();
    Boxes { guest: Guest::new(env, process), open: &mut shell.boxes }
}

/// ブロックを返す。
fn give_back(ctx: &mut Ctx<'_, '_, Shell32>, free: Returns) -> Result<(), End> {
    for (block, what) in free {
        ctx.heap_return(block, what)?;
    }
    Ok(())
}

/// C: から `parts` の道筋を引く。
fn walk(ctx: &mut Ctx<'_, '_, Shell32>, parts: &[Vec<u16>]) -> Result<HostPath, End> {
    let mut path = HostPath::new(Vec::new());
    for part in parts {
        let listed = children(&mut ctx.base(), &path)?;
        let found = listed.into_iter().find(|(name, kind)| *kind == Kind::Directory && name.to_units().into_iter().map(fold_unit).eq(part.iter().map(|&unit| fold_unit(unit))));
        let (name, _) = found.ok_or(unsupported(API, Shell32Case::ItemGone))?;
        path = child(&path, &name);
    }
    Ok(path)
}

/// `parts` のフォルダーの中身。
fn entries(ctx: &mut Ctx<'_, '_, Shell32>, parts: &[Vec<u16>]) -> Result<Vec<Entry>, End> {
    let path = walk(ctx, parts)?;
    let mut found = Vec::new();
    for (name, kind) in children(&mut ctx.base(), &path)? {
        let facts = facts_of(ctx, &child(&path, &name), kind)?;
        found.push(Entry { name: name.to_units(), folder: facts.folder, hidden: facts.hidden, system: facts.system, subfolders: facts.subfolders });
    }
    Ok(found)
}

impl Carry<Shell32> for Ask {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Shell32>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        let reply = match self {
            Self::Call { free, target, args } => {
                give_back(ctx, free)?;
                let target = match target {
                    Target::Export(Export::ImageList) => ctx.entry_address(Dll::Comctl32, Export::ImageList.name())?,
                    Target::Export(Export::LoadLibrary) => ctx.whole().0.api_gate(Dll::Kernel32, Export::LoadLibrary.name())?,
                    Target::Export(export) => ctx.whole().0.api_gate(Dll::User32, export.name())?,
                    Target::Guest(target) => target,
                };
                let args = args.into_iter().map(Arg::Value).collect();
                return Ok(Carried::Later(Reply::Call(Callback { target, args, then: keep.then() })));
            }
            Self::Allocate { free, bytes } => {
                give_back(ctx, free)?;
                Told::Value(heap_copy(ctx, API, &bytes)?)
            }
            Self::Procedure => Told::Value(ctx.whole().0.api_gate(Dll::Sakeshell32, "BrowseDlgProc")?),
            Self::List(parts) => Told::Entries(entries(ctx, &parts)?),
            Self::Ansi(units) => {
                let mut bytes = ansi(&units, ctx.core().code_page).ok_or(unsupported(API, Shell32Case::UnreadableExecuteText))?;
                bytes.push(0);
                Told::Value(heap_copy(ctx, API, &bytes)?)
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
        match arrived {
            Arrived::Returned(result, _) => Ok(Told::Value(result)),
            Arrived::Long(..) => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
            Arrived::Woken(_) => Err(state("手続きの戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}
