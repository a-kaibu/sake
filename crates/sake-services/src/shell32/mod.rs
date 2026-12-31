//! shell32 の関数と、その状態。

use sake_user32::desk::Desk;
use sake_save::Save;

mod browse;
mod calls;
pub mod host;
pub use sake_shell32_core::cases;
mod change;
mod com;
pub(super) mod malloc;
mod needs;
pub(super) mod drag;
pub(super) mod execute;
pub(super) mod fileinfo;
mod item;
mod store;
mod sysicons;
pub(super) mod icon;
pub(super) mod operation;

use sake::win::ctx::DllState as _;
use sake::win::leaf::{Reads, enter};
use sake::win::state;

/// shell32 の状態。他に触れるのはプロセスの核と他の DLL への口 (`needs.rs`) だけ。
#[derive(Debug, Default, Save)]
pub struct Shell32 {
    /// 処理の関数が分け合う覚え。
    pub(crate) known: sake_shell32_core::shell::Known,
    /// 開いているフォルダーの箱。
    boxes: sake_ordered::BTreeMap<u32, sake_shell32_core::browse::Open>,
    /// ウィンドウのプロパティの保管所。
    pub(crate) stores: sake_shell32_core::store::Stores,
    /// ExtractIconA がファイルを読んでいる要求。
    reads: sake_ordered::BTreeMap<kome::IoId, u32>,
}

static INTERFACES: [&sake::win::ole32::com::Interface; 4] = [&store::IPROPERTYSTORE, &store::IUNKNOWN, &item::ISHELLITEM, &item::IUNKNOWN];

sake::win::leaf::leaf!(Shell32, Shell32, over Desk, reads READS, interfaces &INTERFACES);

/// ファイルの読み込みの続き。
const READS: Reads = Reads {
    settled: |loans, process, at, finished| icon::settled(&mut enter(loans, process, at)?, finished),
    resumed: None,
    forget: |loans, win, io| {
        let (shell32, _, _) = Shell32::lend(loans, win.process()).ok_or(state("shell32 の状態"))?;
        shell32.reads.remove(&io);
        Ok(())
    },
};

/// この DLL の関数の表。src/shell32/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &browse::APIS,
    &calls::APIS,
    &change::APIS,
    &sysicons::APIS,
    &malloc::APIS,
    &drag::APIS,
    &execute::APIS,
    &store::APIS,
    &fileinfo::APIS,
    &icon::APIS,
    &operation::APIS,
];

impl sake::win::ctx::SetsLastError for Shell32 {}
