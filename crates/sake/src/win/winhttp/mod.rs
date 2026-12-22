//! winhttp の関数。

pub mod cases;
mod proxy;

/// winhttp の状態 (プロセスの [`crate::win::Windows`] の一部)。プロキシの設定は始めの設定から変わらないので自分の状態を持たず、
/// 触れるのはプロセスの核だけであることを、空の型で表す。
#[derive(Debug, Default)]
pub struct Winhttp;

impl crate::win::ctx::DllState for Winhttp {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.winhttp, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.winhttp
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Winhttp`] の [`crate::win::api::Dll::tables`])。win/winhttp/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &proxy::APIS,
];

impl crate::win::ctx::SetsLastError for Winhttp {}
