//! advapi32 の関数と、その状態。

mod acl;
pub mod cases;
mod crypt;
mod descriptor;
mod needs;
pub(super) mod registry;
pub(super) mod sid;
pub(super) mod token;
mod username;

/// advapi32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Advapi32 {
    /// レジストリ。
    pub(in crate::win) registry: registry::Registry,
    /// 暗号のサービスの提供者とハッシュ。
    crypt: crypt::Crypt,
    /// 利用者。
    account: username::Account,
}

impl crate::win::ctx::SetsLastError for Advapi32 {}

impl crate::win::ctx::DllState for Advapi32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.advapi32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.advapi32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Advapi32`] の [`crate::win::api::Dll::tables`])。win/advapi32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 11] = [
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
