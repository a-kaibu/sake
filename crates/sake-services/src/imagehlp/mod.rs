//! imagehlp (実行ファイルの像) の関数。

use sake_save::Save;

pub mod cases;
pub(super) mod checksum;
pub(super) mod tree;

/// imagehlp の状態 (プロセスごと。`sake_windows::leaves` が持つ)。関数は何も覚えない。
#[derive(Debug, Default, Save)]
pub struct Imagehlp;

sake::win::leaf::leaf!(Imagehlp, Imagehlp);

/// この DLL の関数の表。src/imagehlp/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &checksum::APIS,
    &tree::APIS,
];

impl sake::win::ctx::SetsLastError for Imagehlp {}
