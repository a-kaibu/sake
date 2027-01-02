//! プロセスの根 (`chroot`)。名前はここから引き、ここより上へは上がらない。

use crate::{Answer, Failure};
use crate::processes::Process;

use super::{NodeId, Tree};

impl Tree {
    /// プロセス `process` の根。
    pub(crate) fn root_of(&self, process: Process) -> NodeId {
        match self.roots.get(&process) {
            Some(&root) => root,
            None => Tree::ROOT,
        }
    }

    /// 今のプロセスの根。
    pub(crate) fn root(&self) -> NodeId {
        self.root_of(self.process)
    }

    /// `process` の根を `root` にする。`None` は始めの根 (プロセスが終わった時も)。前の根を使い終える。
    pub(crate) fn root_at(&mut self, process: Process, root: Option<NodeId>) -> Answer<Option<NodeId>> {
        let before = match root {
            Some(root) if root != Tree::ROOT => {
                self.hold(root);
                self.roots.insert(process, root)
            }
            Some(_) | None => self.roots.remove(&process),
        };
        let Some(before) = before else { return Ok(None) };
        self.release(before)
    }

    /// 根に使われているディレクトリ。
    pub(crate) fn roots(&self) -> impl Iterator<Item = NodeId> {
        self.roots.values().copied()
    }

    /// ディレクトリ `id` が、今の根かその下にあるか。
    ///
    /// # 契約
    /// - 拒む: 親をたどれなければ [`Failure`]
    pub(crate) fn reachable(&self, id: NodeId) -> Result<bool, Failure> {
        self.within(id, self.root())
    }
}
