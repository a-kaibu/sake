//! LSA の問い合わせの関数。処理は [`sake_advapi32_core::lsa`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_advapi32_core::lsa::by_name::{LookupNames, LookupNames2};
use sake_advapi32_core::lsa::by_sid::LookupSids;
use sake_advapi32_core::lsa::call::Lsa;
use sake_advapi32_core::lsa::query::QueryInformationPolicy;
use sake_advapi32_core::lsa::rights::EnumerateAccountRights;

use crate::Advapi32;

/// LSA の問い合わせの関数。
pub static APIS: [Api; 5] = [
    api!(Advapi32, "LsaQueryInformationPolicy", step(lsa) QueryInformationPolicy),
    api!(Advapi32, "LsaEnumerateAccountRights", step(lsa) EnumerateAccountRights),
    api!(Advapi32, "LsaLookupNames", step(lsa) LookupNames),
    api!(Advapi32, "LsaLookupNames2", step(lsa) LookupNames2),
    api!(Advapi32, "LsaLookupSids", step(lsa) LookupSids),
];

/// 開いたポリシーと、呼んだプログラムのメモリ。
fn lsa<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Lsa<'a> {
    let process = ctx.process();
    let (advapi, _, _, env) = ctx.layers();
    Lsa { policies: &advapi.policies, guest: Guest::new(env, process) }
}
