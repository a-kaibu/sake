//! shell32 の関数と、その状態。

use sake_user32::desk::Desk;
use sake_save::Save;

mod argv;
mod browse;
pub mod host;
mod change;
pub mod cases;
mod com;
pub(super) mod malloc;
mod needs;
mod parsing;
pub(super) mod folder;
pub(super) mod special;
pub(super) mod itemlist;
pub(super) mod drag;
pub(super) mod execute;
pub(super) mod fileinfo;
mod exetype;
pub(super) mod item;
mod store;
mod sysicons;
pub(super) mod icon;
pub(super) mod prepare;
pub(super) mod directory;
pub(super) mod operation;

use sake::win::ctx::DllState as _;
use sake::win::leaf::{Reads, enter};
use sake::win::state;

/// shell32 の状態。他に触れるのはプロセスの核と他の DLL への口 (`needs.rs`) だけ。
#[derive(Debug, Default, Save)]
pub struct Shell32 {
    /// SHPathPrepareForWriteA を呼んだか (プロセスで最初の呼び出しだけ、最後のエラーが違う)。
    path_prepared: bool,
    /// 開いているフォルダーの箱。
    boxes: sake_ordered::BTreeMap<u32, sake_shell32_core::browse::Open>,
    /// 無いドライブの名前を ITEMIDLIST の呼び出しが読んだか (プロセスで最初の呼び出しだけ、最後のエラーが違う)。
    drive_missed: bool,
    /// 尋ねた利用者のフォルダー。
    pub(crate) lookups: sake_shell32_core::folders::Lookups,
    /// ITEMIDLIST を求めた CSIDL の番号の集合。
    pub(crate) located: u64,
    /// 文書のフォルダーの番号を SHGetFileInfoW で問うたことがあるか。
    pub(crate) documents_listed: bool,
    /// シェルが名前を扱ったか (SHChangeNotify の最後のエラーが変わる)。
    pub(crate) namespace: sake_shell32_core::change::Namespace,
    /// ウィンドウのプロパティの保管所。
    pub(crate) stores: sake_shell32_core::store::Stores,
    /// ExtractIconA がファイルを読んでいる要求。
    reads: sake_ordered::BTreeMap<kome::IoId, u32>,
    /// SHGetFileInfoA が `.exe` を読んでいる要求の、SHFILEINFOA の番地と幅。
    headers: sake_ordered::BTreeMap<kome::IoId, (u32, sake_winapi::word::Word)>,
    /// 道筋から作った項目。
    pub(crate) items: sake_shell32_core::objects::Objects<sake_shell32_core::item::Item>,
}

static INTERFACES: [&sake::win::ole32::com::Interface; 4] = [&store::IPROPERTYSTORE, &store::IUNKNOWN, &item::ISHELLITEM, &item::IUNKNOWN];

sake::win::leaf::leaf!(Shell32, Shell32, over Desk, reads READS, interfaces &INTERFACES);

/// ファイルの読み込みの続き。
const READS: Reads = Reads {
    settled: |loans, process, at, finished| {
        let mut ctx: sake::win::ctx::Ctx<'_, '_, Shell32> = enter(loans, process, at)?;
        if ctx.dll_mut().headers.contains_key(&finished.io) { exetype::settled(&mut ctx, finished) } else { icon::settled(&mut ctx, finished) }
    },
    resumed: None,
    forget: |loans, win, io| {
        let (shell32, _, _) = Shell32::lend(loans, win.process()).ok_or(state("shell32 の状態"))?;
        shell32.reads.remove(&io);
        shell32.headers.remove(&io);
        Ok(())
    },
};

/// この DLL の関数の表。src/shell32/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &argv::APIS,
    &browse::APIS,
    &change::APIS,
    &sysicons::APIS,
    &malloc::APIS,
    &folder::APIS,
    &special::APIS,
    &itemlist::APIS,
    &parsing::APIS,
    &drag::APIS,
    &execute::APIS,
    &store::APIS,
    &item::APIS,
    &fileinfo::APIS,
    &icon::APIS,
    &prepare::APIS,
    &directory::APIS,
    &operation::APIS,
];

impl sake::win::ctx::SetsLastError for Shell32 {}
