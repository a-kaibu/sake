//! dnsapi (DNS の名前) の関数。

pub mod cases;
mod needs;
pub(super) mod names;

/// dnsapi の状態 (プロセスの [`crate::win::Windows`] の一部)。関数は何も覚えない。
#[derive(Debug, Default)]
pub struct Dnsapi;

crate::win::leaf::leaf!(Dnsapi, Dnsapi);

/// この DLL の関数の表。win/dnsapi/ の下の `static APIS` を全て並べる。
static TABLES: [&[crate::win::api::Api]; 1] = [
    &names::APIS,
];

impl crate::win::ctx::SetsLastError for Dnsapi {}
