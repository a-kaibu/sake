//! プロパティシートの本体の頼みの運び方。手続きの扱いは [`sake_comctl32_core::sheet::dialog`] が持つ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, Dll, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::outside::Library;
use sake_comctl32_core::sheet::dialog::{PropertySheet, Request, Sheets, Target, Told};
use sake_save::Save;
use sake_winapi::guest::Guest;

use crate::sheet::block_of;
use crate::{Comctl32, needs};

const API: &str = "PropertySheetA";

pub static APIS: [Api; 3] = [
    api!(Comctl32, "PropertySheet", narrow step(sheets) PropertySheet::<false>),
    api!(Comctl32, "PropertySheetA", narrow step(sheets) PropertySheet::<false>),
    api!(Comctl32, "PropertySheetW", narrow step(sheets) PropertySheet::<true>),
];

/// 手続きの借りるもの。
pub(crate) fn sheets<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Sheets<'a> {
    let process = ctx.process();
    let (own, _, _, env) = ctx.layers();
    Sheets { guest: Guest::new(env, process), pages: &mut own.pages, sheets: &mut own.sheets }
}

/// ブロックを返す。
fn give_back(ctx: &mut Ctx<'_, '_, Comctl32>, free: Vec<(u32, &'static str)>) -> Result<(), End> {
    for (block, what) in free {
        ctx.heap_return(block, what)?;
    }
    Ok(())
}

impl Carry<Comctl32> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        let reply = match self {
            Self::Call { free, target, args } => {
                give_back(ctx, free)?;
                return match target {
                    Target::Export(export) => {
                        let dll = match export.library() {
                            Library::User32 => Dll::User32,
                            Library::Gdi32 => Dll::Gdi32,
                            Library::Uxtheme => Dll::Uxtheme,
                            Library::Sakeuser32 => Dll::Sakeuser32,
                            Library::Comctl32 => Dll::Comctl32,
                        };
                        needs::call(ctx, (dll, export.name()), args, keep)
                    }
                    Target::Guest(target) => Ok(needs::call_guest(target, args, keep)),
                };
            }
            Self::Allocate { free, bytes } => {
                give_back(ctx, free)?;
                Told::Value(block_of(ctx, API, &bytes)?)
            }
            Self::Free(free) => {
                give_back(ctx, free)?;
                Told::Done
            }
            Self::Procedure => Told::Value(ctx.whole().0.api_gate(Dll::Sakecomctl32, "PropSheetDlgProc")?),
            Self::ClearError => {
                ctx.set_last_error(WinError::SUCCESS)?;
                Told::Done
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        needs::returned(arrived).map(Told::Value)
    }
}
