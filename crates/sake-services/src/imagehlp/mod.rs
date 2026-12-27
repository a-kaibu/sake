//! imagehlp (実行ファイルの像) の関数。

use kome::IoId;
use sake_ordered::BTreeMap;
use sake_save::Save;

pub mod cases;
pub(super) mod certificate;
pub(super) mod checksum;
pub(super) mod digest;
pub(super) mod tree;

/// imagehlp の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Imagehlp {
    /// ファイルの読み書きを待っている証明書の関数 (要求の番号ごと)。
    #[save(1)]
    jobs: BTreeMap<IoId, certificate::Job>,
}

sake::win::leaf::leaf!(Imagehlp, Imagehlp, continues digest::Feeding, reads certificate::READS);

/// この DLL の関数の表。src/imagehlp/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &certificate::APIS,
    &checksum::APIS,
    &digest::APIS,
    &tree::APIS,
];

impl sake::win::ctx::SetsLastError for Imagehlp {}
