//! mpr の関数。

pub mod cases;
pub(super) mod network;

/// mpr の状態 (プロセスの [`crate::win::Windows`] の一部)。mpr の関数は自分の状態を持たず、触れるのはプロセスの核と
/// 他の DLL への口 (`needs.rs`) だけであることを、空の型で表す。
#[derive(Debug, Default)]
pub struct Mpr;

impl crate::win::ctx::DllState for Mpr {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.mpr, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.mpr
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Mpr`] の [`crate::win::api::Dll::tables`])。win/mpr/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &network::APIS,
];

impl crate::win::ctx::SetsLastError for Mpr {}
