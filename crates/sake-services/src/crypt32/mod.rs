//! crypt32 (証明書と暗号の文字列) の関数。

use sake::win::ctx::DllState as _;
use sake::win::leaf::enter;
use sake_save::Save;

pub mod cases;
mod certs;
pub(super) mod decode;
pub(super) mod encode;
mod needs;
mod query;

/// crypt32 の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Crypt32 {
    /// 開いた署名のメッセージと証明書の入れ物。
    #[save(1, absent = query::Opened::default())]
    opened: query::Opened,
    /// ファイルを読むのを待つ CryptQueryObject。
    #[save(2, absent = sake_ordered::BTreeMap::new())]
    reads: sake_ordered::BTreeMap<kome::IoId, query::Waiting>,
    /// 渡して放していない CERT_CONTEXT (番地ごと)。
    #[save(3, absent = sake_ordered::BTreeMap::new())]
    contexts: sake_ordered::BTreeMap<u32, certs::Handed>,
}

sake::win::leaf::leaf!(Crypt32, Crypt32, reads READS);

/// ファイルの読み込みの続き。
const READS: sake::win::leaf::Reads = sake::win::leaf::Reads {
    settled: |loans, process, at, finished| query::settled(&mut enter(loans, process, at)?, finished),
    resumed: None,
    forget: |loans, win, io| {
        let (crypt32, _, _) = Crypt32::lend(loans, win.process()).ok_or(sake::win::state("crypt32 の状態"))?;
        crypt32.reads.remove(&io);
        Ok(())
    },
};

/// この DLL の関数の表。src/crypt32/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &decode::APIS,
    &encode::APIS,
    &query::APIS,
    &certs::APIS,
];

impl sake::win::ctx::SetsLastError for Crypt32 {}
