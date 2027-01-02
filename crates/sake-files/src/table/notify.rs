//! 開いたものの持ち主と、用意ができたときに送るシグナル (`O_ASYNC`・`F_SETOWN`・`F_SETSIG`)。
//!
//! 持ち主と番号は開いたものが持ち、写した記述子が分け合う。知らせの `si_fd` は、`O_ASYNC` を付けた記述子の番号。

use crate::table::{Status, Table, Target};
use crate::terminal::{Aim, Raise, Raised, Waking};
use crate::{Answer, Files};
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
                let signal = Raise::Ready { number: signaling.number, ready, fd: signaling.fd, by: signaling.by };
                self.raised.push(Raised { aim: signaling.owner, signal });
            }
        }
    }
}

impl<S: Store> Files<S> {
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
