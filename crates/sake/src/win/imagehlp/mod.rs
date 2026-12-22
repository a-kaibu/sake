//! imagehlp (実行ファイルの像) の関数。

pub mod cases;
pub(super) mod checksum;

/// imagehlp の状態 (プロセスの [`crate::win::Windows`] の一部)。関数は何も覚えない。
#[derive(Debug, Default)]
pub struct Imagehlp;

impl crate::win::ctx::DllState for Imagehlp {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.imagehlp, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.imagehlp
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Imagehlp`] の [`crate::win::api::Dll::tables`])。win/imagehlp/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &checksum::APIS,
];

impl crate::win::ctx::SetsLastError for Imagehlp {}
