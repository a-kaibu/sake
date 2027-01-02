//! 持たれている鍵と、待っている鍵の並び (`/proc/locks` の元)。

use sake_ordered::BTreeMap;

use super::record::{Extent, Owner};
use super::{Lock, Locked};
use crate::shown::Shown;
use crate::store::Store;
use crate::table::{Table, Target};
use crate::volume::Mounted;
use crate::{Answer, Files};

/// 鍵の持ち主。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Holder {
    /// ファイル全体の鍵を持つ、開いたもの。
    Whole(u64),
    /// 範囲の鍵の持ち主。
    Range(Owner),
}

/// 鍵の出し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockKind {
    /// `flock` の鍵。
    Flock,
    /// プロセスの範囲の鍵。
    Posix,
    /// 開いたものの範囲の鍵。
    Ofd,
}

/// 鍵を取ったときのこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    pid: u32,
    /// 取った順。新しいほど大きい。
    serial: u64,
}

/// 鍵を待っているスレッドの頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Blocked {
    pub(crate) file: Locked,
    /// 待たせている持ち主。
    pub(crate) blocker: Holder,
    pub(crate) waiter: Waiter,
}

/// 鍵の並びに要る、鍵のほかに覚えること。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Noted {
    stamps: BTreeMap<(Locked, Holder), Stamp>,
    blocked: BTreeMap<u32, Blocked>,
    serial: u64,
}

impl Noted {
    /// 覚えることの無い表。
    pub(crate) const fn new() -> Noted {
        Noted { stamps: BTreeMap::new(), blocked: BTreeMap::new(), serial: 0 }
    }

    /// プロセス `pid` が `holder` として `file` の鍵を取った。持ち続けている持ち主の順は変わらない。
    pub(crate) fn taken(&mut self, file: Locked, holder: Holder, pid: u32) {
        if !self.stamps.contains_key(&(file, holder)) {
            self.serial = self.serial.saturating_add(1);
            self.stamps.insert((file, holder), Stamp { pid, serial: self.serial });
        }
    }

    /// `holder` の `file` の鍵は無くなった。
    pub(crate) fn dropped(&mut self, file: Locked, holder: Holder) {
        self.stamps.remove(&(file, holder));
    }

    /// スレッド `thread` が待ち始める。
    pub(crate) fn block(&mut self, thread: u32, blocked: Blocked) {
        self.blocked.insert(thread, blocked);
    }

    /// スレッド `thread` は待っていない。
    pub(crate) fn unblock(&mut self, thread: u32) {
        self.blocked.remove(&thread);
    }

    /// プロセス `pid` のスレッドは、どれも待っていない。
    pub(crate) fn unblock_process(&mut self, pid: u32) {
        self.blocked.retain(|_, blocked| blocked.waiter.pid != pid);
    }
}

/// 鍵を待っているもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waiter {
    /// 出し方。
    pub kind: LockKind,
    /// 種類。
    pub lock: Lock,
    /// 頼んだプロセス。
    pub pid: u32,
    /// 範囲。
    pub extent: Extent,
}

/// 持たれている鍵一つと、それを待つもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedLock {
    /// 出し方。
    pub kind: LockKind,
    /// 種類。
    pub lock: Lock,
    /// 取ったプロセス。開いたものの範囲の鍵は持たない。
    pub pid: Option<u32>,
    /// 鍵の付くものの `fstat`。
    pub shown: Shown,
    /// 鍵の付くもののある所。
    pub mounted: Mounted,
    /// 範囲。
    pub extent: Extent,
    /// 待っているもの。
    pub waiters: Vec<Waiter>,
}

/// ファイル全体の範囲。
pub(crate) const WHOLE: Extent = Extent { first: 0, last: u64::MAX };

impl Locked {
    /// この鍵の付く先を指す、開いたものの指す先。
    const fn target(self) -> Target {
        match self {
            Locked::Node(node) => Target::Node(node),
            Locked::Pipe(id) => Target::PipeRead(id),
            Locked::Socket(id) => Target::Socket(id),
            Locked::Anonymous => Target::Counter(0),
            Locked::Ring(id) => Target::Ring(id),
            Locked::Port(port) => Target::Outside(port),
        }
    }
}

impl Table {
    /// 持たれている鍵の、持ち主と範囲。
    fn held_locks(&self) -> Vec<(Locked, Holder, Lock, Extent)> {
        let mut held = Vec::new();
        for (file, holder, lock) in self.locks.iter() {
            held.push((file, Holder::Whole(holder), lock, WHOLE));
        }
        for (file, owner, extent, lock) in self.records.held() {
            held.push((file, Holder::Range(owner), lock, extent));
        }
        held
    }
}

impl<S: Store> Files<S> {
    /// 持たれている全ての鍵。新しい持ち主のものから並ぶ。
    ///
    /// # 契約
    /// - 後: 鍵ごとに一つと、待っているもの @test(lock_listing_matches_linux)
    pub fn locks_listed(&self) -> Answer<Vec<ListedLock>> {
        let mut held = self.table.held_locks();
        let serial = |file: Locked, holder: Holder| self.table.noted.stamps.get(&(file, holder)).map(|stamp| stamp.serial);
        held.sort_by_key(|&(file, holder, _, _)| std::cmp::Reverse(serial(file, holder)));
        let mut listed = Vec::new();
        for (file, holder, lock, extent) in held {
            listed.push(self.listed_lock(file, holder, (lock, extent))?);
        }
        Ok(listed)
    }

    fn listed_lock(&self, file: Locked, holder: Holder, (lock, extent): (Lock, Extent)) -> Answer<ListedLock> {
        let noted = &self.table.noted;
        let (kind, pid) = match holder {
            Holder::Whole(_) => (LockKind::Flock, noted.stamps.get(&(file, holder)).map(|stamp| stamp.pid)),
            Holder::Range(Owner::Table(_)) => (LockKind::Posix, noted.stamps.get(&(file, holder)).map(|stamp| stamp.pid)),
            Holder::Range(Owner::Open(_)) => (LockKind::Ofd, None),
        };
        let mut waiters = Vec::new();
        for blocked in noted.blocked.values() {
            if blocked.file == file && blocked.blocker == holder {
                waiters.push(blocked.waiter);
            }
        }
        let (shown, mounted) = (self.shown_target(file.target())?, self.volume_of(file.target())?.mounted);
        Ok(ListedLock { kind, lock, pid, shown, mounted, extent, waiters })
    }
}
