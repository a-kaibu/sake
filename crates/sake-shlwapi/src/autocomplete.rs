//! Edit の自動補完 (`SHAutoComplete`) の表。処理は `sake_shlwapi_core::autocomplete` にある。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, Widths, api};
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_shlwapi_core::autocomplete::{AutoComplete, Found, Probe};

use super::{Shlwapi, needs};

/// Edit の自動補完の関数。
pub static APIS: [Api; 1] = [
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "SHAutoComplete", step(needs::stateless) AutoComplete, loads Unmeasured) },
];

impl Carry<Shlwapi> for Probe {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Shlwapi>, keep: Keep<N>) -> Result<Carried<Found, N>, End> {
        let Probe(hwnd) = self;
        let at = ctx.at();
        let edit = needs::own_edit(ctx, Hwnd(hwnd.0), at.thread);
        let com = needs::com_initialized(ctx, at.thread);
        Ok(Carried::Now(Found { edit, com }, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Found, End> {
        Err(state("その場で済む頼みに、戻りが届いた"))
    }
}
