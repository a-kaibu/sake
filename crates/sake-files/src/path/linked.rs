//! 在るものに、もう一つの名前を付ける。

use crate::notice::{Change, Entry};
use crate::store::Store;
use crate::table::Target;
use crate::tree::{NodeId, WRITE, named};
use crate::{Answer, Files, Manner, Refusal};

use super::Path;

impl<S: Store> Files<S> {
    /// 記述子の開いているものに、名前 `to` を付ける (Linux の `linkat` の `AT_EMPTY_PATH`)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、木の外のものなら `Refusal::CrossDevice`、他は [`Files::link`] と同じ
    /// - 後: `to` が同じものを指す @test(sake-linux::native processes_behave_like_linux)
    pub fn link_open(&mut self, fd: i32, to: Path<'_>) -> Answer<()> {
        match self.table.description(fd)?.target {
            Target::Node(id) | Target::Fifo { node: id, .. } => self.link_node(id, to),
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Terminal { .. } | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Process(_) | Target::Listener(_) | Target::Ring(_) => Err(Refusal::CrossDevice.into()),
        }
    }

    pub(crate) fn link_node(&mut self, id: NodeId, to: Path<'_>) -> Answer<()> {
        let found = match self.rules.manner {
            Manner::Xnu => {
                self.tree.linkable(id)?;
                let found = self.vacant_name(to)?;
                self.tree.permit(found.parent, self.own, WRITE)?;
                found
            }
            Manner::Linux => {
                let found = self.vacant_name(to)?;
                if self.tree.is_shared(id)? != self.tree.is_shared(found.parent)? || self.tree.instance(id)? != self.tree.instance(found.parent)? {
                    return Err(Refusal::CrossDevice.into());
                }
                self.tree.enterable(found.parent, self.own)?;
                self.tree.linkable(id)?;
                found
            }
        };
        let name = named(found.last, Refusal::Exists)?;
        self.tree.name(found.parent, name.clone(), id)?;
        self.tree.tell_alone(id, Change::Attributes)?;
        self.tree.tell_entry(found.parent, &name, false, Entry::Created);
        Ok(())
    }
}
