//! comctl32 の関数と、その状態。

pub mod cases;
pub(super) mod init;

/// comctl32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Comctl32 {
    /// `InitCommonControlsEx` で登録した種類 (ICC_* のビット)。
    pub(super) registered: u32,
}

impl crate::win::ctx::DllState for Comctl32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.comctl32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.comctl32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Comctl32`] の [`crate::win::api::Dll::tables`])。win/comctl32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &init::APIS,
];

impl crate::win::ctx::SetsLastError for Comctl32 {}
