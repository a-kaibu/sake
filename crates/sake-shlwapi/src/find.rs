//! shlwapi の部分文字列を探す関数の表。処理は `sake_shlwapi_core::find::calls` にある。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_shlwapi_core::find::calls::{Finding, Prepare, Prepared, StrRStrIA, StrRStrIW, StrStrA, StrStrIA, StrStrIW, StrStrW};

use super::{Shlwapi, needs};

/// 部分文字列を探す関数。
pub static APIS: [Api; 6] = [
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "StrRStrIA", step(needs::searching) Finding<StrRStrIA>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "StrRStrIW", step(needs::searching) Finding<StrRStrIW>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "StrStrA", step(needs::searching) Finding<StrStrA>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "StrStrIA", step(needs::searching) Finding<StrStrIA>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "StrStrIW", step(needs::searching) Finding<StrStrIW>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "StrStrW", step(needs::searching) Finding<StrStrW>) },
];

impl Carry<Shlwapi> for Prepare {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Shlwapi>, keep: Keep<N>) -> Result<Carried<Prepared, N>, End> {
        let converted = if self.walks { needs::walk_characters(ctx, self.api)? } else { None };
        let sorted = self.sorts && needs::first_compare(ctx)?;
        Ok(Carried::Now(Prepared { converted, sorted }, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Prepared, End> {
        Err(state("その場で済む頼みに、戻りが届いた"))
    }
}
