//! rpcrt4 (RPC) の、UUID と文字列の関数。

pub mod cases;
mod needs;
pub(super) mod uuid;

/// rpcrt4 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Rpcrt4 {
    /// 自分を初期化したか ([`uuid`])。
    started: bool,
    /// UuidCreateSequential の、時刻の残り。
    ticks: uuid::Ticks,
    /// UuidCreateSequential の、時計の列と番地の元。
    node: Option<[u8; 16]>,
}

impl crate::win::ctx::DllState for Rpcrt4 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.rpcrt4, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.rpcrt4
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Rpcrt4`] の [`crate::win::api::Dll::tables`])。win/rpcrt4/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &uuid::APIS,
];

impl crate::win::ctx::SetsLastError for Rpcrt4 {}
