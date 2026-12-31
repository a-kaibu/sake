//! ローカルのセキュリティの方針 (LSA) の関数。処理は [`sake_advapi32_core::lsa`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_advapi32_core::lsa::by_name::{LookupNames, LookupNames2};
use sake_advapi32_core::lsa::by_sid::LookupSids;
use sake_advapi32_core::lsa::call::Lsa;
use sake_advapi32_core::lsa::names::{GetUserName, LookupPrivilegeName, lsa_free_memory, lsa_nt_status_to_win_error};
use sake_advapi32_core::lsa::policy::{Policy, lsa_add_account_rights, lsa_close, lsa_open_policy};
use sake_advapi32_core::lsa::query::QueryInformationPolicy;
use sake_advapi32_core::lsa::rights::EnumerateAccountRights;

use crate::Advapi32;
use crate::sid::{blocks, guest};

/// LSA の関数。
pub static APIS: [Api; 12] = [
    api!(Advapi32, "LsaOpenPolicy", pure(policy) lsa_open_policy),
    api!(Advapi32, "LsaClose", pure(policy) lsa_close),
    api!(Advapi32, "LsaAddAccountRights", pure(policy) lsa_add_account_rights),
    api!(Advapi32, "LsaGetUserName", step(lsa) GetUserName),
    api!(Advapi32, "LsaLookupPrivilegeName", step(lsa) LookupPrivilegeName),
    api!(Advapi32, "LsaNtStatusToWinError", pure(guest) lsa_nt_status_to_win_error),
    api!(Advapi32, "LsaFreeMemory", pure(blocks) lsa_free_memory),
    api!(Advapi32, "LsaQueryInformationPolicy", step(lsa) QueryInformationPolicy),
    api!(Advapi32, "LsaEnumerateAccountRights", step(lsa) EnumerateAccountRights),
    api!(Advapi32, "LsaLookupNames", step(lsa) LookupNames),
    api!(Advapi32, "LsaLookupNames2", step(lsa) LookupNames2),
    api!(Advapi32, "LsaLookupSids", step(lsa) LookupSids),
];

/// ポリシーのハンドルの関数が借りるもの。
fn policy<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Policy<'a> {
    let process = ctx.process();
    let (advapi, _, core, env) = ctx.layers();
    Policy { guest: Guest::new(env, process), policies: &mut advapi.policies, elevated: core.start.elevated }
}

/// 開いたポリシーと、呼んだプログラムのメモリ。
fn lsa<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Lsa<'a> {
    let process = ctx.process();
    let (advapi, _, _, env) = ctx.layers();
    Lsa { policies: &advapi.policies, guest: Guest::new(env, process) }
}
