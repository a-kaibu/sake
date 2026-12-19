//! version の関数と、その状態。

pub mod cases;
pub(super) mod fileversion;
mod needs;

/// version の状態 (プロセスの [`crate::win::Windows`] の一部)。version の関数は自分の状態を持たず、触れるのはプロセスの核と
/// 他の DLL への口 (`needs.rs`) だけであることを、空の型で表す。
#[derive(Debug, Default)]
pub struct Version;

impl crate::win::ctx::DllState for Version {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.version, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.version
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Version`] の [`crate::win::api::Dll::tables`])。win/version/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &fileversion::APIS,
];

impl crate::win::ctx::SetsLastError for Version {}
