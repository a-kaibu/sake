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
mod registry;
mod sid;
mod token;
mod trace;
pub mod userenv;
mod username;

/// advapi32 の状態。
#[derive(Debug, Default, Save)]
pub struct Advapi32 {
    /// レジストリ。
    #[save(1)]
    pub(crate) registry: registry::Registry,
    /// 暗号のサービスの提供者とハッシュ。
    #[save(2)]
    crypt: crypt::Crypt,
    /// 利用者。
    #[save(3)]
    account: username::Account,
    /// 資格情報の置き場。
    #[save(4, absent = sake_advapi32_core::store::Store::default())]
    credentials: sake_advapi32_core::store::Store,
    /// 開いた LSA のポリシー。
    #[save(5)]
    pub(crate) policies: sake_advapi32_core::lsa::Policies,
    /// 登録した ETW の提供者。
    #[save(6, absent = sake_advapi32_core::trace::Providers::default())]
    pub(crate) providers: sake_advapi32_core::trace::Providers,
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
    &lsa::names::APIS,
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
