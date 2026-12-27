//! shell32 の関数と、その状態。

use sake_user32::desk::Desk;
use sake_save::Save;

mod argv;
mod change;
pub mod cases;
pub(super) mod malloc;
mod needs;
pub(super) mod folder;
pub(super) mod special;
pub(super) mod itemlist;
pub(super) mod drag;
pub(super) mod execute;
pub(super) mod fileinfo;
mod sysicons;
pub(super) mod icon;
pub(super) mod prepare;
pub(super) mod directory;
pub(super) mod operation;

/// shell32 の状態。他に触れるのはプロセスの核と他の DLL への口 (`needs.rs`) だけ。
#[derive(Debug, Default, Save)]
pub struct Shell32 {
    /// SHPathPrepareForWriteA を呼んだか (プロセスで最初の呼び出しだけ、最後のエラーが違う)。
    #[save(1)]
    path_prepared: bool,
    /// 尋ねた利用者のフォルダー。
    #[save(2)]
    pub(crate) lookups: sake_shell32_core::folders::Lookups,
    /// ITEMIDLIST を求めた CSIDL の番号の集合。
    #[save(3, absent = 0)]
    pub(crate) located: u64,
    /// 文書のフォルダーの番号を SHGetFileInfoW で問うたことがあるか。
    #[save(4, absent = false)]
    pub(crate) documents_listed: bool,
    /// シェルが名前を扱ったか (SHChangeNotify の最後のエラーが変わる)。
    #[save(5)]
    pub(crate) namespace: sake_shell32_core::change::Namespace,
}

sake::win::leaf::leaf!(Shell32, Shell32, over Desk);

/// この DLL の関数の表。src/shell32/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &argv::APIS,
    &change::APIS,
    &sysicons::APIS,
    &malloc::APIS,
    &folder::APIS,
    &special::APIS,
    &itemlist::APIS,
    &drag::APIS,
    &execute::APIS,
    &fileinfo::APIS,
    &icon::APIS,
    &prepare::APIS,
    &directory::APIS,
    &operation::APIS,
];

impl sake::win::ctx::SetsLastError for Shell32 {}
