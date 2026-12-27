//! dnsapi (DNS の名前) の関数。

use sake_save::Save;

pub mod cases;
mod compare;
mod copy;
mod guest;
mod needs;
pub(super) mod names;
mod records;

/// dnsapi の状態 (プロセスごと。`sake_windows::leaves` が持つ)。関数は何も覚えない。
#[derive(Debug, Default, Save)]
pub struct Dnsapi;

sake::win::leaf::leaf!(Dnsapi, Dnsapi);

/// この DLL の関数の表。src/dnsapi/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &compare::APIS,
    &copy::APIS,
    &names::APIS,
    &records::APIS,
];

impl sake::win::ctx::SetsLastError for Dnsapi {}
