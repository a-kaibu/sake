//! ws2_32 (Windows ソケット) の関数と、その状態。

pub(super) mod address;
pub mod cases;
mod needs;
pub(super) mod resolve;
pub(super) mod socket;
pub(super) mod startup;

use std::collections::BTreeMap;

use kome::ThreadId;

/// ws2_32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Ws2_32 {
    /// WSAStartup が成功して、まだ WSACleanup で返していない数。
    pub(in crate::win) started: u32,
    /// ソケットの表。
    sockets: socket::Sockets,
    /// スレッドごとの inet_ntoa の入れ物 (プロセスのヒープのブロック)。スレッドの終わりに返す。
    pub(in crate::win) texts: BTreeMap<ThreadId, u32>,
}

impl crate::win::ctx::DllState for Ws2_32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.ws2_32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.ws2_32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Ws2_32`] の [`crate::win::api::Dll::tables`])。win/ws2_32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 5] = [
    &resolve::APIS,
    &socket::APIS,
    &socket::options::APIS,
    &address::APIS,
    &startup::APIS,
];

impl crate::win::ctx::SetsLastError for Ws2_32 {}
