//! プロセスの根 (`chroot`)。名前はここから引き、ここより上へは上がらない。

use crate::{Answer, Failure};
use crate::processes::Process;

use super::{NodeId, Tree};
use super::mounts::Spot;

impl Tree {
    /// プロセス `process` の根。
    pub(crate) fn root_of(&self, process: Process) -> Spot {
        match self.roots.get(&process) {
            Some(&root) => root,
            None => self.mounts.top(self.mounts.space_of(process)),
        }
    }

    /// 今のプロセスの根。
    pub(crate) fn root(&self) -> Spot {
        self.root_of(self.process)
    }

    /// `process` の根を `root` にする。`None` は名前空間の根 (プロセスが終わった時も)。前の根を使い終える。
    pub(crate) fn root_at(&mut self, process: Process, root: Option<Spot>) -> Answer<Option<NodeId>> {
        let before = match root {
            Some(root) if root != self.mounts.top(self.mounts.space_of(process)) => {
                self.hold(root.node);
                self.roots.insert(process, root)
            }
            Some(_) | None => self.roots.remove(&process),
        };
        let Some(before) = before else { return Ok(None) };
        self.release(before.node)
    }

    /// 根に使われているディレクトリ。
    pub(crate) fn roots(&self) -> impl Iterator<Item = Spot> {
        self.roots.values().copied()
    }

    /// ディレクトリ `id` が、今の根かその下にあるか。
    ///
    /// # 契約
    /// - 拒む: 親をたどれなければ [`Failure`]
    pub(crate) fn reachable(&self, id: Spot) -> Result<bool, Failure> {
        self.within(id, self.root())
    }
}
