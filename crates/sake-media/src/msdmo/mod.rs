//! msdmo (DirectX Media Object) のメディアの型の関数。

use sake_save::Save;

pub mod cases;
pub(super) mod mediatype;
mod needs;

/// msdmo の状態 (プロセスごと。`sake_windows::leaves` が持つ)。関数は何も覚えない。
#[derive(Debug, Default, Save)]
pub struct Msdmo;

sake::win::leaf::leaf!(Msdmo, Msdmo);

/// この DLL の関数の表。src/msdmo/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &mediatype::APIS,
];

impl sake::win::ctx::SetsLastError for Msdmo {}
