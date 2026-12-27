//! 列挙の写しを作る。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake_windowscodecs_core::metadata::duplicate::{CopyListing, Enumerations, State};

use super::*;

/// 表の行が借りる状態。
pub(super) fn enumerations<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    State { listings: windowscodecs, guest: Guest::new(env, process) }
}

impl Enumerations for Windowscodecs {
    fn is_listing(&self, at: u32) -> bool {
        matches!(self.objects.kind_ref(at), Some(Object::Names(_)))
    }
}

impl Carry<Windowscodecs> for CopyListing {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        const API: &str = "IEnumString::Clone";
        let listing = listing_at(ctx, API, self.of)?;
        retain(ctx, API, listing.source.owner)?;
        let copy = made(ctx, Object::Names(Listing { copied: true, ..listing }))?;
        Ok(Carried::Now(copy, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("列挙の写しの頼みは後から届かない"))
    }
}
