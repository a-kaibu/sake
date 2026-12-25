//! rpcrt4 (RPC) の、UUID と文字列の関数。

use sake_save::Save;

pub mod cases;
mod needs;
pub(super) mod uuid;

/// rpcrt4 の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Rpcrt4 {
    /// 自分を初期化したか ([`uuid`])。
    #[save(1)]
    started: bool,
    /// UuidCreateSequential の、時刻の残り。
    #[save(2)]
    ticks: sake_ole32_core::sequential::Ticks,
    /// UuidCreateSequential の、時計の列と番地の元。
    #[save(3)]
    node: Option<[u8; 16]>,
}

sake::win::leaf::leaf!(Rpcrt4, Rpcrt4);

/// この DLL の関数の表。src/rpcrt4/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &uuid::APIS,
];

impl sake::win::ctx::SetsLastError for Rpcrt4 {}
