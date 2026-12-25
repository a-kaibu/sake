//! ws2_32 (Windows ソケット) の関数と、その状態。

pub mod address;
pub mod cases;
mod needs;
pub mod resolve;
pub mod socket;
pub mod startup;

use sake_save::Save;
use std::collections::BTreeMap;

use kome::ThreadId;

/// ws2_32 の状態。
#[derive(Debug, Default, Save)]
pub struct Ws2_32 {
    /// WSAStartup が成功して、まだ WSACleanup で返していない数。
    #[save(1)]
    pub(crate) started: u32,
    /// ソケットの表。
    #[save(2)]
    sockets: socket::Sockets,
    /// スレッドごとの inet_ntoa の入れ物 (プロセスのヒープのブロック)。スレッドの終わりに返す。
    #[save(3)]
    texts: BTreeMap<ThreadId, u32>,
}

sake::win::leaf::leaf!(Ws2_32, Ws2_32, hooks sake::win::leaf::Hooks { thread_ended: Some(address::thread_ended), ..sake::win::leaf::Hooks::NONE });

/// この DLL の関数の表。src/ws2_32/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 5] = [
    &resolve::APIS,
    &socket::APIS,
    &socket::options::APIS,
    &address::APIS,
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
