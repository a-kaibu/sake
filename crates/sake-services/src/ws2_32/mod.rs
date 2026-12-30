//! ws2_32 (Windows ソケット) の関数と、その状態。

pub mod address;
mod connected;
mod datagram;
mod selected;
mod waits;
pub mod cases;
pub mod resolve;
mod shared;
mod sockets;
pub mod startup;

use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::{ObjectId, SignalOp, ThreadId};
use sake::win::leaf::Bell;
use sake::win::api::{Api, Widths};
use sake::win::ctx::Ctx;
use sake::win::step::{Guest, Halt};

use sake_net_core::address::calls::Texts;

use crate::sakenet::Sakenet;

/// ws2_32 の状態。
#[derive(Debug, Default, Save)]
pub struct Ws2_32 {
    /// WSAStartup が成功して、まだ WSACleanup で返していない数。
    pub(crate) started: u32,
    /// ソケットの表。
    sockets: sake_net_core::sockets::Table,
    /// inet_ntoa の入れ物。
    texts: Texts,
    /// ソケットの呼び出しで止まっているスレッドの、続ける呼び出し。
    waiting: BTreeMap<ThreadId, waits::Waiting>,
    /// 止まったことのあるスレッドごとの鈴。スレッドの終わりに返す。
    bells: BTreeMap<ThreadId, ObjectId>,
    /// 名前の答えを呼ぶ側に待っているスレッドの `getaddrinfo`。
    looking: BTreeMap<ThreadId, resolve::Looking>,
}

sake::win::leaf::leaf!(Ws2_32, Ws2_32, beside Sakenet, hooks sake::win::leaf::Hooks { thread_ended: Some(address::thread_ended), waits: Some(waits::WAITS), ..sake::win::leaf::Hooks::NONE });

/// この DLL の関数の表。src/ws2_32/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &resolve::APIS,
    &sockets::APIS,
    &address::APIS,
    &connected::APIS,
    &datagram::APIS,
    &selected::APIS,
    &startup::APIS,
];

impl sake::win::ctx::SetsLastError for Ws2_32 {}

/// 32 ビットのプログラムの呼び出しだけを扱う行。
const fn only_32_bit(api: Api) -> Api {
    Api { widths: Widths::Narrow, ..api }
}

/// 呼んだプロセスのメモリ。
fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Ws2_32>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}

/// ソケットの状態を借り直し、スレッドを起こせる、呼び出しの全て。
struct Calling<'a, 'w, 'e>(&'a mut Ctx<'w, 'e, Ws2_32>);

/// 呼び出しの全てを借りる。
const fn calling<'a, 'w, 'e>(ctx: &'a mut Ctx<'w, 'e, Ws2_32>) -> Calling<'a, 'w, 'e> {
    Calling(ctx)
}

/// 鈴を鳴らせる呼び出し。
trait Ringing {
    /// 鈴 `bells` を鳴らす。
    fn ring(&mut self, bells: Vec<Bell>) -> Result<(), Halt>;
}

impl Ringing for Calling<'_, '_, '_> {
    fn ring(&mut self, bells: Vec<Bell>) -> Result<(), Halt> {
        for bell in bells {
            self.0.env().kernel.signal(bell.process, bell.object, SignalOp::Set(1))?;
        }
        Ok(())
    }
}

/// 状態を借りない関数のビュー。
const fn unit(_: &mut Ctx<'_, '_, Ws2_32>) {}

impl Ws2_32 {
    /// 終わったスレッド `thread` の鈴を、覚えから外す。
    fn bell_left(&mut self, thread: ThreadId) -> Option<ObjectId> {
        self.waiting.remove(&thread);
        self.bells.remove(&thread)
    }
}
