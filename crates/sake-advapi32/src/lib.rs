//! advapi32 の関数と、その状態。

use sake_save::Save;

#[cfg(flux)]
extern crate flux_core;

mod access;
mod account;
mod acl;
pub mod bcrypt;
pub mod ncrypt;
pub mod bcryptprimitives;
pub mod cases;
mod cng_guest;
mod cred;
mod credstore;
mod crypt;
mod descriptor;
mod entries;
mod handled;
mod named;
mod needs;
mod privilege;
mod lsa;
mod perf;
mod registry;
mod sid;
mod token;
mod trace;
mod unicode;
pub mod userenv;
mod username;

/// advapi32 の状態。
#[derive(Debug, Default, Save)]
pub struct Advapi32 {
    /// レジストリ。
    pub(crate) registry: registry::Registry,
    /// 暗号のサービスの提供者とハッシュ。
    crypt: crypt::Crypt,
    /// 利用者。
    account: username::Account,
    /// 資格情報の置き場。
    credentials: sake_advapi32_core::store::Store,
    /// 開いた LSA のポリシー。
    pub(crate) policies: sake_advapi32_core::lsa::Policies,
    /// 登録した ETW の提供者。
    pub(crate) providers: sake_advapi32_core::trace::Providers,
    /// 性能カウンターの提供側と問い合わせ。
    pub(crate) perf: sake_advapi32_core::perf::Perf,
}

impl sake::win::ctx::SetsLastError for Advapi32 {}

sake::win::leaf::leaf!(Advapi32, Advapi32, entries &ENTRIES);

/// export しない入口。
static ENTRIES: [sake::win::api::Api; 1] = [registry::PENDING_ENTRY];

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &access::APIS,
    &account::APIS,
    &acl::APIS,
    &cred::APIS,
    &credstore::APIS,
    &crypt::APIS,
    &descriptor::APIS,
    &entries::APIS,
    &lsa::APIS,
    &trace::APIS,
    &perf::APIS,
    &unicode::APIS,
    &lsa::names::APIS,
    &lsa::query::APIS,
    &named::APIS, &handled::APIS,
    &registry::APIS,
    &registry::values::APIS,
    &registry::get::APIS,
    &registry::info::APIS,
    &registry::listing::APIS,
    &sid::APIS,
    &sid::known::APIS,
    &sid::memory::APIS,
    &sid::text::APIS,
    &privilege::APIS,
    &token::APIS,
    &username::APIS,
];
