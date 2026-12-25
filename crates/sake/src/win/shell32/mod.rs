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
pub(super) mod fileinfo;
pub(super) mod icon;
pub(super) mod prepare;

/// shell32 の状態 (プロセスの [`crate::win::Windows`] の一部)。他に触れるのはプロセスの核と他の DLL への口 (`needs.rs`) だけ。
#[derive(Debug, Default)]
pub struct Shell32 {
    /// SHPathPrepareForWriteA を呼んだか (プロセスで最初の呼び出しだけ、最後のエラーが違う)。
    path_prepared: bool,
    /// 尋ねた利用者のフォルダー。
    pub(in crate::win) lookups: folder::Lookups,
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Shell32`] の [`crate::win::api::Dll::tables`])。win/shell32/ の下の `static APIS` を全て並べる。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 10] = [
    &argv::APIS,
    &malloc::APIS,
    &folder::APIS,
    &special::APIS,
    &itemlist::APIS,
    &drag::APIS,
    &execute::APIS,
    &fileinfo::APIS,
    &icon::APIS,
    &prepare::APIS,
];

impl crate::win::ctx::SetsLastError for Shell32 {}
