//! version の関数と、その状態。

pub mod cases;
mod fileversion;
mod needs;
mod otherfile;

use sake::win::user32::desk::Desk;
use sake_save::Save;
use sake::win::api::Api;
use sake::win::ctx::DllState as _;
use sake::win::leaf::{Reads, enter};
use sake::win::state;

use crate::shell32::Shell32;

/// 読み込み中のファイルの版の情報の問い合わせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct VersionRead {
    /// 呼ばれた関数。
    #[save(1)]
    api: &'static Api,
    /// 問い合わせ。
    #[save(2)]
    query: fileversion::Query,
}

/// version の状態。
#[derive(Debug, Default, Save)]
pub struct Version {
    /// 版の情報を読んでいるファイルの問い合わせ (要求の番号ごと)。
    #[save(1)]
    reads: std::collections::BTreeMap<kome::IoId, VersionRead>,
}

sake::win::leaf::leaf!(Version, Version, over Desk, beside Shell32, reads READS);

/// ファイルの読み込みの続き。
const READS: Reads = Reads {
    settled: |loans, process, at, finished| otherfile::settled(&mut enter(loans, process, at)?, finished),
    resumed: None,
    forget: |loans, win, io| {
        let (version, _, _) = Version::lend(loans, win.process()).ok_or(state("version の状態"))?;
        version.reads.remove(&io);
        Ok(())
    },
};

/// この DLL の関数の表。src/version/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &fileversion::APIS,
];

impl sake::win::ctx::SetsLastError for Version {}
