//! advapi32 の関数と、その状態。

#[cfg(flux)]
extern crate flux_core;

mod acl;
pub mod cases;
mod crypt;
mod descriptor;
mod needs;
mod registry;
mod sid;
mod token;
mod username;

/// advapi32 の状態。
#[derive(Debug, Default)]
pub struct Advapi32 {
    /// レジストリ。
    pub(crate) registry: registry::Registry,
    /// 暗号のサービスの提供者とハッシュ。
    crypt: crypt::Crypt,
    /// 利用者。
    account: username::Account,
}

impl sake::win::ctx::SetsLastError for Advapi32 {}

sake::win::leaf::leaf!(Advapi32, Advapi32);

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 11] = [
    &acl::APIS,
    &crypt::APIS,
    &descriptor::APIS,
    &registry::APIS,
    &registry::values::APIS,
    &sid::APIS,
    &sid::known::APIS,
    &sid::memory::APIS,
    &sid::text::APIS,
    &token::APIS,
    &username::APIS,
];
