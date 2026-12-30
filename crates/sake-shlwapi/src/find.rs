//! shlwapi の部分文字列を探す関数の表。処理は `sake_shlwapi_core::find::calls` にある。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_shlwapi_core::find::calls::{Finding, Prepare, Prepared, StrRStrIA, StrRStrIW, StrStrA, StrStrIA, StrStrIW, StrStrW};

use super::{Shlwapi, needs};

/// 部分文字列を探す関数。
pub static APIS: [Api; 6] = [
    api!(Shlwapi, "StrRStrIA", step(needs::texts) Finding<StrRStrIA>),
    api!(Shlwapi, "StrRStrIW", step(needs::texts) Finding<StrRStrIW>),
    api!(Shlwapi, "StrStrA", step(needs::texts) Finding<StrStrA>),
    api!(Shlwapi, "StrStrIA", step(needs::texts) Finding<StrStrIA>),
    api!(Shlwapi, "StrStrIW", step(needs::texts) Finding<StrStrIW>),
    api!(Shlwapi, "StrStrW", step(needs::texts) Finding<StrStrW>),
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
