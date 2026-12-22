//! shell32 の関数と、その状態。

pub mod cases;
pub(super) mod malloc;
mod needs;
pub(super) mod special;
pub(super) mod itemlist;
pub(super) mod drag;
pub(super) mod execute;
pub(super) mod fileinfo;
pub(super) mod folderpath;
pub(super) mod icon;

/// shell32 の状態 (プロセスの [`crate::win::Windows`] の一部)。shell32 の関数は自分の状態を持たず、触れるのはプロセスの核と
/// 他の DLL への口 (`needs.rs`) だけであることを、空の型で表す。
#[derive(Debug, Default)]
pub struct Shell32;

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
    &malloc::APIS,
    &special::APIS,
    &itemlist::APIS,
    &drag::APIS,
    &execute::APIS,
    &fileinfo::APIS,
    &folderpath::APIS,
    &icon::APIS,
];

impl crate::win::ctx::SetsLastError for Shell32 {}
