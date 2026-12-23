//! shlwapi (シェルの軽い道具) の関数。状態はパスの関数と IsOS の初めの呼び出しと、SHAllocShared のブロックと、SHCreateMemStream の流れだけ。

pub mod cases;
mod autocomplete;
mod blocks;
mod fdsa;
mod find;
mod identity;
pub(in crate::win) mod memstream;
mod path;
mod needs;
mod search;
mod url;

/// shlwapi の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Shlwapi {
    /// IsOS に問うた、一度だけの準備をする種類。
    asked: identity::Asked,
    /// SHAllocShared のハンドルと、ブロックの持ち主。
    shared: std::collections::BTreeMap<u32, blocks::Owner>,
    /// SHCreateMemStream の流れ。
    memory: memstream::MemStreams,
}

impl crate::win::ctx::DllState for Shlwapi {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.shlwapi, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.shlwapi
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Shlwapi`] の [`crate::win::api::Dll::tables`])。win/shlwapi/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 10] = [
    &autocomplete::APIS,
    &blocks::APIS,
    &fdsa::APIS,
    &find::APIS,
    &identity::APIS,
    &memstream::APIS,
    &path::APIS,
    &path::join::APIS,
    &search::APIS,
    &url::APIS,
];

impl crate::win::ctx::SetsLastError for Shlwapi {}
