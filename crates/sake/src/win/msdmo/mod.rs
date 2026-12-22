//! msdmo (DirectX Media Object) のメディアの型の関数。

pub mod cases;
pub(super) mod mediatype;
mod needs;

/// msdmo の状態 (プロセスの [`crate::win::Windows`] の一部)。関数は何も覚えない。
#[derive(Debug, Default)]
pub struct Msdmo;

impl crate::win::ctx::DllState for Msdmo {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.msdmo, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.msdmo
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Msdmo`] の [`crate::win::api::Dll::tables`])。win/msdmo/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &mediatype::APIS,
];

impl crate::win::ctx::SetsLastError for Msdmo {}
