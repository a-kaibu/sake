//! imagehlp (実行ファイルの像) の関数。

use kome::IoId;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_imagehlp_core::calls;
use sake_winfiles::searching::Searching;
use sake_imagehlp_core::tree::calls::{make_sure_directory_path_exists, search_tree_for_file};

pub(super) mod certificate;
pub(super) mod digest;

/// imagehlp の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Imagehlp {
    /// ファイルの読み書きを待っている証明書の関数 (要求の番号ごと)。
    jobs: BTreeMap<IoId, certificate::Job>,
}

sake::win::leaf::leaf!(Imagehlp, Imagehlp, continues digest::Feeding, reads certificate::READS);

/// 検査和の関数。処理は sake-imagehlp-core。
static CHECKSUM: [sake::win::api::Api; 1] = [sake::win::api::api!(Imagehlp, "CheckSumMappedFile", pure(guest) calls::check_sum_mapped_file)];

/// ディレクトリの関数。処理は sake-imagehlp-core。
static TREE: [sake::win::api::Api; 2] = [
    sake::win::api::api!(Imagehlp, "MakeSureDirectoryPathExists", pure(files) make_sure_directory_path_exists),
    sake::win::api::api!(Imagehlp, "SearchTreeForFile", pure(files) search_tree_for_file),
];

/// 関数の文脈から、ファイルの名前と記憶域を借りる。
fn files<'a>(ctx: &'a mut Ctx<'_, '_, Imagehlp>) -> &'a mut dyn Searching {
    ctx
}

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
    &TREE,
];

impl sake::win::ctx::SetsLastError for Imagehlp {}
