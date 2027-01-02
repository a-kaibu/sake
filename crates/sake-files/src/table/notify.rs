//! 開いたものの持ち主と、用意ができたときに送るシグナル (`O_ASYNC`・`F_SETOWN`・`F_SETSIG`)。
//!
//! 持ち主と番号は開いたものが持ち、写した記述子が分け合う。知らせの `si_fd` は、`O_ASYNC` を付けた記述子の番号。

use crate::table::{Status, Table, Target};
use crate::shown::SocketKind;
use crate::terminal::{Aim, Raise, Raised, Waking};
use crate::{Answer, Files};
use sake_net_core::inet::streams::Arrived;
use sake_net_core::local::Shut;
use sake_num::{Absent, OrAbsent as _};
use crate::store::Store;

/// 開いたものの、知らせの送り先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signaling {
    /// 送り先。番号 0 は持ち主なし (種類は `F_GETOWN_EX` が答える)。
    pub owner: Aim,
    /// 持ち主を決めた利用者 (送り先へ送ってよいかを決める)。
    pub by: u32,
    /// `F_SETSIG` のシグナル。0 は既定 (`SIGIO` を、原因の欄なしで)。
    pub number: u8,
    /// `O_ASYNC` を付けた記述子。
    pub fd: i32,
}

/// 何も決めていない開いたものの送り先。
const SILENT: Signaling = Signaling { owner: Aim::Thread(0), by: 0, number: 0, fd: 0 };

impl Table {
    /// パイプ `id` を読む向きと書く向きに、開いたものがあるか。
    pub(super) fn sides(&self, id: u64) -> (bool, bool) {
        let mut sides = (false, false);
        for description in self.descriptions.values() {
            match description.target {
                Target::PipeRead(pipe) if pipe == id => sides.0 = true,
                Target::PipeWrite(pipe) if pipe == id => sides.1 = true,
                Target::Fifo { pipe, .. } if pipe == id => {
                    sides.0 |= description.opened.access.reads();
                    sides.1 |= description.opened.access.writes();
                }
                Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Node(_) | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => {}
            }
        }
        sides
    }

    /// パイプ `pipe` の片側の最後が閉じれば、残った側 (`sides` は読む側と書く側があるか) の持ち主に知らせる。
    pub(super) fn parted(&mut self, pipe: u64, (read, write): (bool, bool)) {
        if read != write {
            self.alert(pipe, if read { Waking::Input } else { Waking::Output });
        }
    }

    /// 開いたもの `id` の送り先。
    fn signaling(&self, id: u64) -> Signaling {
        self.notifications.get(&id).copied().absent(Absent::Omitted, SILENT)
    }

    /// パイプ `pipe` の `side` の端を `O_ASYNC` で開いているものの持ち主へ、`ready` を知らせる。
    pub(crate) fn alert(&mut self, pipe: u64, ready: Waking) {
        for (id, signaling) in &self.notifications {
            let Some(description) = self.descriptions.get(id) else { continue };
            if !description.opened.status.has(Status::ASYNC) || signaling.owner.number() == 0 {
                continue;
            }
            let reading = matches!(ready, Waking::Input);
            let listens = match description.target {
                Target::PipeRead(object) => object == pipe && reading,
                Target::PipeWrite(object) => object == pipe && !reading,
                Target::Fifo { pipe: object, .. } => object == pipe && if reading { description.opened.access.reads() } else { description.opened.access.writes() },
                Target::Node(_) | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => false,
            };
            if listens {
                let signal = Raise::Ready { number: signaling.number, ready, fd: signaling.fd, by: signaling.by, held: None };
                self.raised.push(Raised { aim: signaling.owner, signal });
            }
        }
    }

    /// ソケット `id` を `O_ASYNC` で開いているものの持ち主へ、`ready` を知らせる。
    ///
    /// 流れのソケットの読める知らせは、そのソケットを読んで待っているスレッドがあれば送らない
    /// (Linux の `SOCKWQ_ASYNC_WAITDATA`)。
    pub(crate) fn alert_socket(&mut self, id: u64, ready: Waking) {
        let held = (matches!(ready, Waking::Input | Waking::Hangup) && self.waits_for_data(id)).then_some(id);
        for (object, signaling) in &self.notifications {
            let Some(description) = self.descriptions.get(object) else { continue };
            if !description.opened.status.has(Status::ASYNC) || signaling.owner.number() == 0 {
                continue;
            }
            if matches!(description.target, Target::Socket(socket) | Target::Inet(socket) if socket == id) {
                let signal = Raise::Ready { number: signaling.number, ready, fd: signaling.fd, by: signaling.by, held };
                self.raised.push(Raised { aim: signaling.owner, signal });
            }
        }
    }

    /// ソケット `id` の読みは、データを待つ間の知らせを止めるものか (つながった TCP と `AF_UNIX` の流れ)。
    pub(crate) fn waits_for_data(&self, id: u64) -> bool {
        self.streams.holds(id) || self.sockets.get(&id).is_some_and(|socket| socket.kind == SocketKind::Stream) && self.pairs.holds(id)
    }

    /// `AF_UNIX` の流れと順番付きのソケット `id` の相手へ知らせる。
    pub(crate) fn alert_peer(&mut self, id: u64, ready: Waking) {
        if let Some(peer) = self.pairs.peer(id) {
            self.alert_socket(peer, ready);
        }
    }

    /// `AF_INET` の流れのソケット `id` の相手へ知らせる。
    pub(crate) fn alert_far(&mut self, id: u64, ready: Waking) {
        if let Some(peer) = self.streams.peer(id) {
            self.alert_socket(peer, ready);
        }
    }

    /// 相手の終わりが `AF_INET` の流れのソケット `id` に届いたことを知らせる。状態の替わった知らせとデータの届いた知らせの
    /// 二つで、送る向きも閉じていれば先の知らせは切断。
    pub(crate) fn alert_finished(&mut self, id: u64) {
        let closed = self.streams.halves(id).write;
        self.alert_socket(id, if closed { Waking::Hangup } else { Waking::Input });
        self.alert_socket(id, Waking::Input);
    }

    /// 閉じた相手の `arrived` (終わりか切断) を、流れのソケット `peer` に届ける。`finished_before` は、相手が送る向きを
    /// 先に閉じていたか (閉じていれば、終わりは知らせてある)。
    pub(crate) fn far_parted(&mut self, peer: u64, arrived: Arrived, finished_before: bool) {
        match arrived {
            Arrived::End => {
                self.finish_arrived(peer);
                if !finished_before {
                    self.alert_finished(peer);
                }
            }
            Arrived::Reset => {
                self.ports.forget_remnant(peer);
                self.alert_socket(peer, Waking::Error);
            }
        }
    }

    /// `AF_UNIX` の流れのソケット `id` が `shut` の向きを閉じたことを、相手に知らせる。相手の両向きが閉じれば切断、
    /// 片向きなら読める知らせ。
    pub(crate) fn alert_shutdown(&mut self, id: u64, shut: Shut) {
        self.alert_peer(id, if shut.read && shut.write { Waking::Hangup } else { Waking::Input });
    }

    /// `AF_INET` の接続が断られたことを `id` に知らせる (誤りと状態の替わりの二つ)。
    pub(crate) fn alert_refused(&mut self, id: u64) {
        self.alert_socket(id, Waking::Error);
        self.alert_socket(id, Waking::Error);
    }

    /// ソケット `id` の送りが入り切らなかった。空きができた時に知らせる。
    pub(crate) fn starve(&mut self, id: u64) {
        self.starved.insert(id);
    }

    /// 空きのできたソケット `writer` に、詰まっていたのなら知らせる。
    pub(crate) fn supplied(&mut self, writer: u64) {
        if self.starved.remove(&writer) {
            self.alert_socket(writer, Waking::Output);
        }
    }
}

impl<S: Store> Files<S> {
    /// 記述子 `fd` を読んで待つ間、知らせを止めるソケット。
    ///
    /// # 契約
    /// - 後: つながった TCP と `AF_UNIX` の流れのソケットだけが値を持つ @test(asynchronous_signals_match_linux)
    #[must_use]
    pub fn hushing_reader(&self, fd: i32) -> Option<u64> {
        let id = self.table.number_of(fd).ok()?;
        match self.table.descriptions.get(&id)?.target {
            Target::Socket(socket) | Target::Inet(socket) => self.table.waits_for_data(socket).then_some(socket),
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Node(_) | Target::Outside(_) | Target::Route(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) | Target::Terminal { .. } => None,
        }
    }

    /// 記述子 `fd` の指すものの送り先。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 決めていなければ、持ち主なし @test(asynchronous_signals_match_linux)
    pub fn signaling(&self, fd: i32) -> Answer<Signaling> {
        Ok(self.table.signaling(self.table.number_of(fd)?))
    }

    /// 記述子 `fd` の指すものの送り先を決める。`by` は決める利用者。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 写した記述子からも同じ持ち主が見える @test(asynchronous_signals_match_linux)
    pub fn set_owner_of_signals(&mut self, fd: i32, owner: Aim, by: u32) -> Answer<()> {
        let id = self.table.number_of(fd)?;
        let signaling = Signaling { owner, by, ..self.table.signaling(id) };
        self.table.notifications.insert(id, signaling);
        Ok(())
    }

    /// `O_ASYNC` を付けた記述子 `fd` を覚える。
    pub(crate) fn signal_from(&mut self, fd: i32) -> Answer<()> {
        let id = self.table.number_of(fd)?;
        let signaling = Signaling { fd, ..self.table.signaling(id) };
        self.table.notifications.insert(id, signaling);
        Ok(())
    }

    /// 記述子 `fd` の指すものの知らせるシグナルを決める。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 写した記述子からも同じ番号が見える @test(asynchronous_signals_match_linux)
    pub fn set_signal_of(&mut self, fd: i32, number: u8) -> Answer<()> {
        let id = self.table.number_of(fd)?;
        let signaling = Signaling { number, ..self.table.signaling(id) };
        self.table.notifications.insert(id, signaling);
        Ok(())
    }
}

impl<S: Store> Files<S> {
    /// 記述子 `fd` のソケットが、`O_ASYNC` の知らせを送れるものか (`AF_UNIX` と `AF_INET`)。
    ///
    /// # 契約
    /// - 後: ソケットでない記述子と、開いていない記述子は偽 @test(asynchronous_signals_match_linux)
    #[must_use]
    pub fn signals_socket(&self, fd: i32) -> bool {
        let description = self.table.number_of(fd).ok().and_then(|id| self.table.descriptions.get(&id));
        description.is_some_and(|description| matches!(description.target, Target::Socket(_) | Target::Inet(_)))
    }
}
