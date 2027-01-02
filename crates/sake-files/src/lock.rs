//! ファイルの鍵。ファイル全体の鍵 (Linux の `flock`) の持ち主は開いたもの (open file description) で、`dup` や fork で
//! 分け合う記述子は同じ鍵を持つ。開いたものが無くなれば鍵も無くなる。範囲の鍵は [`record`]。

use sake_ordered::BTreeMap;

use crate::table::Target;
use crate::tree::NodeId;

mod listing;
pub(crate) mod record;
mod table;
#[cfg(test)]
mod tests;

pub(crate) use self::listing::{Blocked, Holder, Noted, WHOLE};
pub use self::listing::{ListedLock, LockKind, Waiter};
pub use self::record::{Extent, Found};
pub use self::table::{RecordOwner, Taken, Wanted};
pub(crate) use self::record::Records;

/// 鍵の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
    /// 幾つでも同時に持てる。
    Shared,
    /// 一つだけが持てる。
    Exclusive,
}

/// 鍵の付く先 (Linux の inode)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Locked {
    Node(NodeId),
    Pipe(u64),
    Socket(u64),
    /// 名前の無い口 (eventfd・epoll・inotify) は、全てで一つの inode。
    Anonymous,
    /// 輪は、一つずつが別の inode を持つ。
    Ring(u64),
    Port(u32),
}

impl Target {
    /// この指す先の、鍵の付く先。
    const fn locked(self) -> Locked {
        match self {
            Target::Node(node) | Target::Fifo { node, .. } | Target::Terminal { node, .. } => Locked::Node(node),
            Target::PipeRead(id) | Target::PipeWrite(id) => Locked::Pipe(id),
            Target::Socket(id) | Target::Inet(id) | Target::Route(id) => Locked::Socket(id),
            Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Process(_) | Target::Listener(_) => Locked::Anonymous,
            Target::Ring(id) => Locked::Ring(id),
            Target::Outside(port) => Locked::Port(port),
        }
    }
}

/// 持たれている鍵の全て。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Locks(BTreeMap<(Locked, u64), Lock>);

impl Locks {
    /// 鍵の無い表。
    pub(crate) const fn new() -> Locks {
        Locks(BTreeMap::new())
    }

    /// 開いたもの `holder` が `file` に持つ鍵を `wanted` にする。`None` は外す。他の持ち主の鍵とぶつかれば偽で、
    /// Linux と同じく、種類を替えようとしていた前の鍵は失う。
    pub(crate) fn set(&mut self, file: Locked, holder: u64, wanted: Option<Lock>) -> bool {
        let Some(wanted) = wanted else {
            self.0.remove(&(file, holder));
            return true;
        };
        if self.0.get(&(file, holder)) == Some(&wanted) {
            return true;
        }
        self.0.remove(&(file, holder));
        for (_, held) in self.0.range((file, 0)..=(file, u64::MAX)) {
            if wanted == Lock::Exclusive || *held == Lock::Exclusive {
                return false;
            }
        }
        self.0.insert((file, holder), wanted);
        true
    }

    /// `holder` が `file` に `wanted` を持とうとするとき、ぶつかる初めの持ち主。
    pub(crate) fn against(&self, file: Locked, holder: u64, wanted: Lock) -> Option<u64> {
        self.0.range((file, 0)..=(file, u64::MAX)).find(|(key, held)| key.1 != holder && (wanted == Lock::Exclusive || **held == Lock::Exclusive)).map(|(key, _)| key.1)
    }

    /// 持たれている鍵の、付く先と持ち主と種類。
    pub(crate) fn iter(&self) -> impl Iterator<Item = (Locked, u64, Lock)> + '_ {
        self.0.iter().map(|(&(file, holder), &lock)| (file, holder, lock))
    }

    /// 無くなった開いたもの `holder` の鍵を外す。
    pub(crate) fn forget(&mut self, file: Locked, holder: u64) {
        self.0.remove(&(file, holder));
    }
}
