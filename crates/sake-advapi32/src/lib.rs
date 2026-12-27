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
mod crypt;
mod descriptor;
mod entries;
mod handled;
mod named;
mod needs;
mod privilege;
mod registry;
mod sid;
mod token;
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
}

impl sake::win::ctx::SetsLastError for Advapi32 {}

sake::win::leaf::leaf!(Advapi32, Advapi32);

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &access::APIS,
    &account::APIS,
    &acl::APIS,
    &cred::APIS,
    &crypt::APIS,
    &descriptor::APIS,
    &entries::APIS,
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
