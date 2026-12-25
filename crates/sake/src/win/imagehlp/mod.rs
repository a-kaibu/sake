//! imagehlp (実行ファイルの像) の関数。

pub mod cases;
pub(super) mod checksum;

/// imagehlp の状態 (プロセスの [`crate::win::Windows`] の一部)。関数は何も覚えない。
#[derive(Debug, Default)]
pub struct Imagehlp;

crate::win::leaf::leaf!(Imagehlp, Imagehlp);

/// この DLL の関数の表。win/imagehlp/ の下の `static APIS` を全て並べる。
static TABLES: [&[crate::win::api::Api]; 1] = [
    &checksum::APIS,
];

impl crate::win::ctx::SetsLastError for Imagehlp {}
