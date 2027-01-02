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
mod cred;
mod crypt;
mod descriptor;
mod entries;
mod named;
mod lsa;
mod etw;
mod eventlog;
mod perf;
mod registry;
mod service;
mod sid;
mod token;
mod trace;
mod unicode;
pub mod userenv;

/// advapi32 の状態。
#[derive(Debug, Default, Save)]
pub struct Advapi32 {
    /// レジストリ。
    registry: sake_registry_core::Registry,
    /// 暗号のサービスの提供者とハッシュ。
    crypt: sake_advapi32_core::crypt::Crypt,
    /// 資格情報の置き場。
    credentials: sake_advapi32_core::store::Store,
    /// 開いた LSA のポリシー。
    pub(crate) policies: sake_advapi32_core::lsa::Policies,
    /// 登録した ETW の提供者。
    pub(crate) providers: sake_advapi32_core::trace::Providers,
    /// ETW の提供者の登録と活動の番号。
    pub(crate) etw: sake_advapi32_core::etw::Etw,
    /// 開いたイベントログの登録。
    pub(crate) events: sake_advapi32_core::opened::Opened,
    /// サービス制御マネージャー。
    pub(crate) services: sake_advapi32_core::service::Services,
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
    &crypt::APIS,
    &descriptor::APIS,
    &entries::APIS,
    &lsa::APIS,
    &trace::APIS,
    &perf::APIS,
    &eventlog::APIS,
    &etw::APIS,
    &service::APIS,
    &unicode::APIS,
    &named::APIS,
    &registry::APIS,
    &sid::APIS,
    &token::APIS,
];
