//! msdmo (DirectX Media Object) のメディアの型の関数。

pub mod cases;
pub(super) mod mediatype;
mod needs;

/// msdmo の状態 (プロセスの [`crate::win::Windows`] の一部)。関数は何も覚えない。
#[derive(Debug, Default)]
pub struct Msdmo;

crate::win::leaf::leaf!(Msdmo, Msdmo);

/// この DLL の関数の表。win/msdmo/ の下の `static APIS` を全て並べる。
static TABLES: [&[crate::win::api::Api]; 1] = [
    &mediatype::APIS,
];

impl crate::win::ctx::SetsLastError for Msdmo {}
