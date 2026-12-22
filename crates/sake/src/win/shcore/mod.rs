//! shcore (画面の DPI) の関数。

pub mod cases;
mod dpi;

/// shcore の状態 (プロセスの [`crate::win::Windows`] の一部)。DPI はプロセスごとに変わらないので自分の状態を持たず、触れるのは
/// プロセスの核だけであることを、空の型で表す。
#[derive(Debug, Default)]
pub struct Shcore;

impl crate::win::ctx::DllState for Shcore {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.shcore, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.shcore
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Shcore`] の [`crate::win::api::Dll::tables`])。win/shcore/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &dpi::APIS,
];
