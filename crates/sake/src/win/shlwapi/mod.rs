//! shlwapi (シェルの軽い道具) の関数。状態はパスの関数の初めの呼び出しだけ。

pub mod cases;
mod autocomplete;
mod canon;
mod path;
mod needs;

/// shlwapi の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Shlwapi {
    /// パスの関数の初めの呼び出し (A の関数が一度だけ最後のエラーを変える)。
    first: path::FirstCall,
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
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 3] = [
    &autocomplete::APIS,
    &canon::APIS,
    &path::APIS,
];

impl crate::win::ctx::SetsLastError for Shlwapi {}
