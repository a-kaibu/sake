//! shlwapi (シェルの軽い道具) の関数。状態は持たない。

pub mod cases;
mod autocomplete;
mod path;
mod needs;

/// shlwapi の状態 (プロセスの [`crate::win::Windows`] の一部)。今の関数は他の DLL の状態だけを読むので中身は無い。
#[derive(Debug, Default)]
pub struct Shlwapi;

impl crate::win::ctx::DllState for Shlwapi {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.shlwapi, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.shlwapi
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Shlwapi`] の [`crate::win::api::Dll::tables`])。win/shlwapi/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &autocomplete::APIS,
];

impl crate::win::ctx::SetsLastError for Shlwapi {}
