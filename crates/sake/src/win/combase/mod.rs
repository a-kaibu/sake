//! combase (Windows Runtime の初期化) の関数。

pub mod cases;
mod needs;
mod runtime;

/// combase の状態 (プロセスの [`crate::win::Windows`] の一部)。初期化の回数は ole32 の CoInitialize と同じものを数えるので
/// 自分の状態を持たず、触れるのはプロセスの核と他の DLL への口 (`needs.rs`) だけであることを、空の型で表す。
#[derive(Debug, Default)]
pub struct Combase;

impl crate::win::ctx::DllState for Combase {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.combase, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.combase
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Combase`] の [`crate::win::api::Dll::tables`])。win/combase/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &runtime::APIS,
];

impl crate::win::ctx::SetsLastError for Combase {}
