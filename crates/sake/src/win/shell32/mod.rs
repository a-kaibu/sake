//! shell32 の関数と、その状態。

mod argv;
pub mod cases;
pub(super) mod malloc;
mod needs;
pub(super) mod folder;
pub(super) mod special;
pub(super) mod itemlist;
pub(super) mod drag;
pub(super) mod execute;
pub(super) mod icon;

/// shell32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Shell32 {
    /// 尋ねた利用者のフォルダー。
    pub(in crate::win) lookups: folder::Lookups,
}

impl crate::win::ctx::DllState for Shell32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.shell32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.shell32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Shell32`] の [`crate::win::api::Dll::tables`])。win/shell32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 8] = [
    &argv::APIS,
    &malloc::APIS,
    &folder::APIS,
    &special::APIS,
    &itemlist::APIS,
    &drag::APIS,
    &execute::APIS,
    &icon::APIS,
];

impl crate::win::ctx::SetsLastError for Shell32 {}
