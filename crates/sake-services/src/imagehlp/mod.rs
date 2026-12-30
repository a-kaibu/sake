//! imagehlp (実行ファイルの像) の関数。

use kome::IoId;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_imagehlp_core::calls;

pub(super) mod certificate;
pub(super) mod digest;
pub(super) mod tree;

/// imagehlp の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Imagehlp {
    /// ファイルの読み書きを待っている証明書の関数 (要求の番号ごと)。
    jobs: BTreeMap<IoId, certificate::Job>,
}

sake::win::leaf::leaf!(Imagehlp, Imagehlp, continues digest::Feeding, reads certificate::READS);

/// 検査和の関数。処理は sake-imagehlp-core。
static CHECKSUM: [sake::win::api::Api; 1] = [sake::win::api::api!(Imagehlp, "CheckSumMappedFile", pure(guest) calls::check_sum_mapped_file)];

/// 呼んだプロセスのメモリ。
fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Imagehlp>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}

/// この DLL の関数の表。src/imagehlp/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &certificate::APIS,
    &CHECKSUM,
    &digest::APIS,
    &tree::APIS,
];

impl sake::win::ctx::SetsLastError for Imagehlp {}
