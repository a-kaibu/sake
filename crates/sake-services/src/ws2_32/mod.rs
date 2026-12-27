//! ws2_32 (Windows ソケット) の関数と、その状態。

pub mod address;
mod bound;
mod connected;
mod datagram;
mod selected;
mod waits;
pub mod cases;
mod needs;
pub mod resolve;
pub mod socket;
pub mod startup;

use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::{ObjectId, ThreadId};

use crate::sakenet::Sakenet;

/// ws2_32 の状態。
#[derive(Debug, Default, Save)]
pub struct Ws2_32 {
    /// WSAStartup が成功して、まだ WSACleanup で返していない数。
    #[save(1)]
    pub(crate) started: u32,
    /// ソケットの表。
    #[save(2)]
    sockets: socket::Table,
    /// スレッドごとの inet_ntoa の入れ物 (プロセスのヒープのブロック)。スレッドの終わりに返す。
    #[save(3)]
    texts: BTreeMap<ThreadId, u32>,
    /// ソケットの呼び出しで止まっているスレッドの、続ける呼び出し。
    #[save(4, absent = BTreeMap::new())]
    waiting: BTreeMap<ThreadId, waits::Waiting>,
    /// 止まったことのあるスレッドごとの鈴。スレッドの終わりに返す。
    #[save(5, absent = BTreeMap::new())]
    bells: BTreeMap<ThreadId, ObjectId>,
    /// 名前の答えを呼ぶ側に待っているスレッドの `getaddrinfo`。
    #[save(6, absent = BTreeMap::new())]
    looking: BTreeMap<ThreadId, resolve::Looking>,
}

sake::win::leaf::leaf!(Ws2_32, Ws2_32, beside Sakenet, hooks sake::win::leaf::Hooks { thread_ended: Some(address::thread_ended), waits: Some(waits::WAITS), ..sake::win::leaf::Hooks::NONE });

/// この DLL の関数の表。src/ws2_32/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &resolve::APIS,
    &socket::APIS,
    &socket::options::APIS,
    &address::APIS,
    &bound::APIS,
    &connected::APIS,
    &datagram::APIS,
    &selected::APIS,
    &startup::APIS,
];

impl sake::win::ctx::SetsLastError for Ws2_32 {}

impl Ws2_32 {
    /// 終わったスレッド `thread` の inet_ntoa の入れ物を、覚えから外す。
    ///
    /// # 契約
    /// - 後: `thread` の入れ物だけが覚えから無くなる @test(an_ended_thread_leaves_only_its_text)
    /// - 変える: self.texts
    fn text_left(&mut self, thread: ThreadId) -> Option<u32> {
        self.texts.remove(&thread)
    }

    /// 終わったスレッド `thread` の鈴を、覚えから外す。
    fn bell_left(&mut self, thread: ThreadId) -> Option<ObjectId> {
        self.waiting.remove(&thread);
        self.bells.remove(&thread)
    }
}

#[cfg(test)]
mod tests {
    use super::Ws2_32;

    /// 終わったスレッドの入れ物だけが一度だけ外れ、他のスレッドの入れ物は残る。
    #[test]
    fn an_ended_thread_leaves_only_its_text() {
        let [ended, other] = sake_testkit::some_threads().unwrap();
        let mut ws2 = Ws2_32::default();
        ws2.texts.extend([(ended, 0x1000), (other, 0x3000)]);
        assert_eq!([ended, ended, other].map(|thread| ws2.text_left(thread)), [Some(0x1000), None, Some(0x3000)]);
    }
}
