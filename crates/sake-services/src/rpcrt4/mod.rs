//! rpcrt4 (RPC) の、UUID と文字列の関数。処理は `sake-rpcrt4-core`。

use sake_save::Save;

mod uuid;

/// rpcrt4 の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Rpcrt4 {
    /// UUID の関数の状態。
    #[save(1)]
    uuids: sake_rpcrt4_core::uuid::Uuids,
}

sake::win::leaf::leaf!(Rpcrt4, Rpcrt4);

/// この DLL の関数の表。src/rpcrt4/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &uuid::APIS,
];

impl sake::win::ctx::SetsLastError for Rpcrt4 {}
