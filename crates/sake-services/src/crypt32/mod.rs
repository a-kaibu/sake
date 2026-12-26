//! crypt32 (証明書と暗号の文字列) の関数。

use sake_save::Save;

pub mod cases;
pub(super) mod decode;
pub(super) mod encode;
mod needs;

/// crypt32 の状態 (プロセスごと。`sake_windows::leaves` が持つ)。文字列の変換は何も覚えない。
#[derive(Debug, Default, Save)]
pub struct Crypt32;

sake::win::leaf::leaf!(Crypt32, Crypt32);

/// この DLL の関数の表。src/crypt32/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &decode::APIS,
    &encode::APIS,
];

impl sake::win::ctx::SetsLastError for Crypt32 {}
