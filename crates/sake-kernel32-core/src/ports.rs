//! 完了ポートの状態: 知らせの列と、待つスレッドの積み重ね (後から待ったものを先に起こす) と、知らせを受けて動いているスレッドの数。
//!
//! 動いている数が作った時の上限に届いている間は知らせを渡さず、受けたスレッドが別のことを待つと次のスレッドへ渡す (Windows 実機:
//! guest/iocp.golden の woken・limit)。

pub mod attach;
pub mod calls;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;

use kome::{ObjectId, ThreadId};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::guest::Va;

pub use crate::handles::PortKey;
use crate::status::Status;

/// ファイルを結んだポートと、知らせに付ける値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Binding {
    /// 知らせる完了ポート。
    pub port: PortKey,
    /// 知らせに付ける鍵。
    pub key: u32,
}

/// 一つの知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Packet {
    /// 完了の鍵。
    pub key: u32,
    /// OVERLAPPED の番地 (頼んだ知らせでは渡された値のまま)。
    pub overlapped: u32,
    /// 入出力の結果。
    pub status: Status,
    /// 運んだバイト数。
    pub count: u32,
}

/// 知らせを受ける関数と、受けたものを書く場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Want {
    /// GetQueuedCompletionStatus。
    One {
        /// 転送量を書く場所。
        count: Va,
        /// 結んだ値を書く場所。
        key: Va,
        /// OVERLAPPED の番地を書く場所。
        overlapped: Va,
    },
    /// GetQueuedCompletionStatusEx。
    Many {
        /// OVERLAPPED_ENTRY の並び。
        entries: Va,
        /// 並びの長さ。
        room: u32,
        /// 受けた数を書く場所。
        removed: Va,
    },
}

/// 起こしたスレッドへ渡すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Handed {
    /// 届いた知らせ。
    Packet(Packet),
    /// 待つ間にポートが閉じた。
    Abandoned,
}

/// ポートに付いたスレッド (最後に知らせを求めたポートに、次に別のポートで求めるか終わるまで付く)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Worker {
    /// 待つ完了ポート。
    pub port: PortKey,
    /// 動いている (ポートの動いている数に入る) か。
    running: bool,
}

/// 完了ポートの一つ。
#[derive(Debug, Save)]
pub struct Port {
    /// 同時に動かす数の上限。
    limit: u32,
    /// 付いて動いているスレッドの数。
    running: u32,
    /// 届いてまだ渡していない知らせ (古い順)。
    pub packets: VecDeque<Packet>,
    /// 待つスレッド (待ち始めた順)。
    pub waiters: Vec<ThreadId>,
}

/// プロセスの完了ポート。
#[derive(Debug, Default, Save)]
pub struct Ports {
    next: u32,
    /// 鍵から引く完了ポート。
    pub ports: BTreeMap<PortKey, Port>,
    /// 完了ポートで働くスレッド。
    pub workers: BTreeMap<ThreadId, Worker>,
    /// 知らせを受け取り、まだ起きていないスレッド。
    pub handed: BTreeMap<ThreadId, Handed>,
}

/// 待つスレッドへ知らせを一つ渡せるか。
///
/// # 契約
/// - 後: 知らせと待つスレッドがあり、動いている数が上限に届いていなければ真 @kani(port_releases) @test(sake::guests iocp::the_default_host_matches_windows)
const fn releases(packets: usize, waiters: usize, running: u32, limit: u32) -> bool {
    packets > 0 && waiters > 0 && running < limit
}

impl Ports {
    /// どのスレッドもポートに付いていない (スレッドの待ちを数えなくてよい) か。
    ///
    /// # 契約
    /// - 後: 付いたスレッドが無ければ真 @test(the_newest_waiter_takes_the_packet)
    #[must_use]
    pub const fn idle(&self) -> bool {
        self.workers.is_empty()
    }

    /// 上限 `limit`、ハンドルの合図 `ready` の新しいポート。
    ///
    /// # 契約
    /// - 後: 知らせも待つスレッドも無いポートの鍵 @test(the_newest_waiter_takes_the_packet)
    #[flux_rs::spec(fn(&mut Ports, u32, ObjectId) -> PortKey)]
    pub fn insert(&mut self, limit: u32, ready: ObjectId) -> PortKey {
        let key = PortKey::new(self.next, ready);
        self.next = self.next.wrapping_add(1);
        self.ports.insert(key, Port { limit, running: 0, packets: VecDeque::new(), waiters: Vec::new() });
        key
    }

    /// ポート `key` の、渡せるだけの知らせを待つスレッドへ渡す。
    ///
    /// # 契約
    /// - 後: [`releases`] の間、最も後から待ったスレッドへ最も古い知らせを渡して動いている数に入れ、渡したスレッドを渡した順に返す @test(the_newest_waiter_takes_the_packet) @test(a_full_port_waits_for_a_worker_to_block)
    pub fn release(&mut self, key: PortKey) -> Vec<ThreadId> {
        let mut woken = Vec::new();
        let Some(port) = self.ports.get_mut(&key) else { return woken };
        while releases(port.packets.len(), port.waiters.len(), port.running, port.limit) {
            let (Some(thread), Some(packet)) = (port.waiters.pop(), port.packets.pop_front()) else { break };
            port.running = port.running.saturating_add(1);
            self.workers.insert(thread, Worker { port: key, running: true });
            self.handed.insert(thread, Handed::Packet(packet));
            woken.push(thread);
        }
        woken
    }

    /// 付いたポートでスレッド `thread` が動くのをやめる (別のことを待つ、または次の知らせを求める)。
    ///
    /// # 契約
    /// - 後: 動いていたなら付いたポートの動いている数を一つ減らし、[`Ports::release`] の起こすスレッドを返す。他は何もせず空 @test(a_full_port_waits_for_a_worker_to_block)
    pub fn stops(&mut self, thread: ThreadId) -> Vec<ThreadId> {
        let Some(worker) = self.workers.get_mut(&thread).filter(|worker| worker.running) else { return Vec::new() };
        worker.running = false;
        let key = worker.port;
        if let Some(port) = self.ports.get_mut(&key) {
            port.running = port.running.saturating_sub(1);
        }
        self.release(key)
    }

    /// 付いたポートでスレッド `thread` がまた動き出す (上限は見ない)。
    ///
    /// # 契約
    /// - 後: 付いていて動いていなければ、ポートの動いている数を一つ増やす @test(a_full_port_waits_for_a_worker_to_block)
    pub fn runs(&mut self, thread: ThreadId) {
        if let Some(worker) = self.workers.get_mut(&thread).filter(|worker| !worker.running) {
            worker.running = true;
            if let Some(port) = self.ports.get_mut(&worker.port) {
                port.running = port.running.saturating_add(1);
            }
        }
    }

    /// スレッド `thread` がポート `key` に知らせを求める。
    ///
    /// # 契約
    /// - 後: 前のポートで動くのをやめて (同じポートなら次の知らせを他へ渡さずに) `key` に付く。知らせがあり上限に届いていなければ最も古い知らせを受けて動き、他は `None` で動いていないまま。別のポートで起こしたスレッドも返す @test(the_newest_waiter_takes_the_packet) @test(a_full_port_waits_for_a_worker_to_block)
    pub fn ask(&mut self, thread: ThreadId, key: PortKey) -> (Option<Packet>, Vec<ThreadId>) {
        let same = self.workers.get(&thread).is_some_and(|worker| worker.port == key);
        let mut woken = Vec::new();
        if same {
            if self.workers.get(&thread).is_some_and(|worker| worker.running)
                && let Some(port) = self.ports.get_mut(&key)
            {
                port.running = port.running.saturating_sub(1);
            }
        } else {
            woken = self.stops(thread);
        }
        let Some(port) = self.ports.get_mut(&key) else { return (None, woken) };
        let packet = if port.running < port.limit { port.packets.pop_front() } else { None };
        if packet.is_some() {
            port.running = port.running.saturating_add(1);
        }
        self.workers.insert(thread, Worker { port: key, running: packet.is_some() });
        (packet, woken)
    }

    /// 時間切れか、手続きを積まれて中断したスレッド `thread` がポート `key` で待つのをやめて、また動き出す。
    ///
    /// # 契約
    /// - 後: 待っていたなら待つものから外し、付いたポートで動いている数に入れて真。待っていなければ何もせずに偽 @test(a_waiter_that_gives_up_runs_again)
    pub fn leave(&mut self, thread: ThreadId, key: PortKey) -> bool {
        let Some(port) = self.ports.get_mut(&key) else { return false };
        let before = port.waiters.len();
        port.waiters.retain(|waiter| *waiter != thread);
        if port.waiters.len() == before {
            return false;
        }
        self.runs(thread);
        true
    }

    /// 待つスレッド `thread` の待ちが、積まれた手続きを呼ぶために終わる。
    ///
    /// # 契約
    /// - 後: ポートで待っていれば [`Ports::leave`] と同じに外して動き出し、他は付いたポートで [`Ports::runs`] @test(a_worker_that_takes_a_procedure_stops_waiting)
    pub fn alerted(&mut self, thread: ThreadId) {
        let Some(port) = self.workers.get(&thread).map(|worker| worker.port) else { return };
        if !self.leave(thread, port) {
            self.runs(thread);
        }
    }

    /// 終わったスレッドを忘れる。
    ///
    /// # 契約
    /// - 後: `thread` はどのポートにも付かず待っていない。動いていたなら [`Ports::release`] の起こすスレッドを返す。渡して受けられなかった知らせはポートの先頭へ戻す @test(an_ended_worker_makes_room)
    pub fn forget(&mut self, thread: ThreadId) -> Vec<ThreadId> {
        let Some(worker) = self.workers.get(&thread).copied() else { return Vec::new() };
        if let Some(port) = self.ports.get_mut(&worker.port) {
            port.waiters.retain(|waiter| *waiter != thread);
            if let Some(Handed::Packet(packet)) = self.handed.get(&thread).copied() {
                port.packets.push_front(packet);
            }
        }
        self.handed.remove(&thread);
        let woken = self.stops(thread);
        self.workers.remove(&thread);
        woken
    }

    /// ポート `key` を消す。
    ///
    /// # 契約
    /// - 拒む: 無いポートなら `None`
    /// - 後: 残った知らせを捨て、付いたスレッドを離し、待つスレッドに終わりを渡して、起こすスレッドを返す @test(closing_wakes_every_waiter)
    pub fn remove(&mut self, key: PortKey) -> Option<Vec<ThreadId>> {
        let port = self.ports.remove(&key)?;
        self.workers.retain(|_, worker| worker.port != key);
        for thread in &port.waiters {
            self.handed.insert(*thread, Handed::Abandoned);
        }
        Some(port.waiters)
    }
}
