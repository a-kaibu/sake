//! 鍵と、記述子の表。

use super::record::{Extent, Found, Owner};
use super::{Blocked, Holder, Lock, LockKind, Locked, WHOLE, Waiter};
use crate::store::Store;
use crate::table::{Table, Target};
use crate::{Answer, Files};

/// 範囲の鍵の持ち主の選び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordOwner {
    /// 今のプロセスの記述子の表 (`F_SETLK`)。
    Process,
    /// 開いたもの (`F_OFD_SETLK`)。
    Open,
}

/// 範囲の鍵を取ろうとした答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// 取れた (または外した)。
    Done,
    /// 他の持ち主とぶつかる。
    Busy,
    /// 待てば行き詰まる。
    Deadlock,
}

/// 範囲の鍵の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// 持ち主の選び方。
    pub by: RecordOwner,
    /// 範囲。
    pub extent: Extent,
    /// 種類。`None` は外す。
    pub lock: Option<Lock>,
}

impl Table {
    fn owner(&self, fd: i32, by: RecordOwner) -> Answer<(Locked, Owner)> {
        let (holder, target) = self.holder(fd)?;
        let owner = match by {
            RecordOwner::Process => Owner::Table(self.lock_owner()),
            RecordOwner::Open => Owner::Open(holder),
        };
        Ok((target.locked(), owner))
    }

    /// 開いたもの `holder` が無くなったので、その鍵を外す。
    pub(crate) fn unlock(&mut self, holder: u64, target: Target) {
        self.noted.dropped(target.locked(), Holder::Whole(holder));
        self.noted.dropped(target.locked(), Holder::Range(Owner::Open(holder)));
        self.locks.forget(target.locked(), holder);
        self.records.forget(target.locked(), Owner::Open(holder));
    }

    /// 今の記述子の表が `target` の記述子を閉じたので、その表の鍵を外す (Linux の `locks_remove_posix`)。
    pub(crate) fn unlock_table(&mut self, target: Target) {
        let owner = Owner::Table(self.lock_owner());
        self.noted.dropped(target.locked(), Holder::Range(owner));
        self.records.forget(target.locked(), owner);
    }
}

impl<S: Store> Files<S> {
    /// 記述子 `fd` の開いたものの、ファイル全体の鍵を `wanted` にする。`None` は外す。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、名前の指す所だけを開いた記述子なら `Refusal::BadDescriptor`
    /// - 後: 他の開いたものの鍵とぶつかれば偽。同じ種類を持っていなければ、前の鍵は失う。`waits` なら、ぶつかったときに待つことを覚える @test(sake-linux::native processes_behave_like_linux)
    pub fn flock(&mut self, fd: i32, wanted: Option<Lock>, waits: bool) -> Answer<bool> {
        let (holder, target) = self.table.holder(fd)?;
        let (file, thread, pid) = (target.locked(), self.tree.thread(), self.process().0);
        self.table.noted.unblock(thread);
        let against = wanted.and_then(|lock| self.table.locks.against(file, holder, lock).map(|blocker| (lock, blocker)));
        let taken = self.table.locks.set(file, holder, wanted);
        match (taken, wanted) {
            (true, Some(_)) => self.table.noted.taken(file, Holder::Whole(holder), pid),
            (true | false, _) => self.table.noted.dropped(file, Holder::Whole(holder)),
        }
        if let Some((lock, blocker)) = against
            && waits
        {
            self.table.noted.block(thread, Blocked { file, blocker: Holder::Whole(blocker), waiter: Waiter { kind: LockKind::Flock, lock, pid, extent: WHOLE } });
        }
        Ok(taken)
    }

    /// `wanted` とぶつかる鍵。`lock` が無ければ、持ち主自身の掛かる鍵。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、名前の指す所だけを開いた記述子なら `Refusal::BadDescriptor`
    /// - 後: 並びで最初の鍵。何も変えない @test(sake-linux::native processes_behave_like_linux)
    pub fn record_found(&self, fd: i32, wanted: Wanted) -> Answer<Option<Found>> {
        let (file, owner) = self.table.owner(fd, wanted.by)?;
        Ok(match wanted.lock {
            Some(lock) => self.table.records.conflict(file, owner, (wanted.extent, lock)).map(|(_, found)| found),
            None => self.table.records.own(file, owner, wanted.extent),
        })
    }

    /// 範囲の鍵を `wanted` にする。`waits` なら、ぶつかったときに待つことを覚える。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、名前の指す所だけを開いた記述子なら `Refusal::BadDescriptor`
    /// - 後: ぶつかれば何も変えず `Busy`。プロセスの鍵を待つと行き詰まるなら `Deadlock` @test(sake-linux::native processes_behave_like_linux)
    pub fn record_set(&mut self, fd: i32, wanted: Wanted, waits: bool) -> Answer<Taken> {
        let (file, owner) = self.table.owner(fd, wanted.by)?;
        let waiter = self.table.lock_owner();
        let (thread, process) = (self.tree.thread(), self.process().0);
        self.table.records.stop_waiting(waiter);
        self.table.noted.unblock(thread);
        if let Some(lock) = wanted.lock
            && let Some((blocker, _)) = self.table.records.conflict(file, owner, (wanted.extent, lock))
        {
            let deadlocks = waits && wanted.by == RecordOwner::Process && !self.table.records.wait(waiter, blocker);
            if waits && !deadlocks {
                let kind = match wanted.by {
                    RecordOwner::Process => LockKind::Posix,
                    RecordOwner::Open => LockKind::Ofd,
                };
                self.table.noted.block(thread, Blocked { file, blocker: Holder::Range(blocker), waiter: Waiter { kind, lock, pid: process, extent: wanted.extent } });
            }
            return Ok(if deadlocks { Taken::Deadlock } else { Taken::Busy });
        }
        let pid = (wanted.by == RecordOwner::Process).then(|| self.process().0);
        self.table.records.set(file, (owner, pid), (wanted.extent, wanted.lock));
        if self.table.records.own(file, owner, WHOLE).is_some() {
            self.table.noted.taken(file, Holder::Range(owner), process);
        } else {
            self.table.noted.dropped(file, Holder::Range(owner));
        }
        Ok(Taken::Done)
    }

    /// 今のプロセスは、範囲の鍵を待つのをやめた (シグナルの中断)。
    ///
    /// # 契約
    /// - 後: このプロセスを通る行き詰まりは無い @test(sake-linux::native processes_behave_like_linux)
    pub fn stop_waiting(&mut self) {
        let waiter = self.table.lock_owner();
        self.table.records.stop_waiting(waiter);
        let thread = self.tree.thread();
        self.table.noted.unblock(thread);
    }
}
