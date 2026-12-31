//! ファイル全体の鍵 (Linux の `flock`)。持ち主は開いたもの (open file description) で、`dup` や fork で分け合う記述子は
//! 同じ鍵を持つ。開いたものが無くなれば鍵も無くなる。

use sake_ordered::BTreeMap;

use crate::table::Target;
use crate::tree::NodeId;
use crate::{Answer, Files};
use crate::store::Store;

#[cfg(test)]
mod tests;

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
    Port(u32),
}

impl Target {
    /// この指す先の、鍵の付く先。
    const fn locked(self) -> Locked {
        match self {
            Target::Node(node) | Target::Fifo { node, .. } | Target::Terminal { node, .. } => Locked::Node(node),
            Target::PipeRead(id) | Target::PipeWrite(id) => Locked::Pipe(id),
            Target::Socket(id) | Target::Inet(id) | Target::Route(id) => Locked::Socket(id),
            Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) => Locked::Anonymous,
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

    /// 無くなった開いたもの `holder` の鍵を外す。
    pub(crate) fn forget(&mut self, file: Locked, holder: u64) {
        self.0.remove(&(file, holder));
    }
}

impl<S: Store> Files<S> {
    /// 記述子 `fd` の開いたものの、ファイル全体の鍵を `wanted` にする。`None` は外す。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、名前の指す所だけを開いた記述子なら `Refusal::BadDescriptor`
    /// - 後: 他の開いたものの鍵とぶつかれば偽。同じ種類を持っていなければ、前の鍵は失う @test(sake-linux::native processes_behave_like_linux)
    pub fn flock(&mut self, fd: i32, wanted: Option<Lock>) -> Answer<bool> {
        self.table.lock(fd, wanted)
    }
}

impl crate::table::Table {
    fn lock(&mut self, fd: i32, wanted: Option<Lock>) -> Answer<bool> {
        let (holder, target) = self.holder(fd)?;
        Ok(self.locks.set(target.locked(), holder, wanted))
    }

    /// 開いたもの `holder` が無くなったので、その鍵を外す。
    pub(crate) fn unlock(&mut self, holder: u64, target: Target) {
        self.locks.forget(target.locked(), holder);
    }
}
