//! 在るものに、もう一つの名前を付ける。

use crate::notice::{Change, Entry};
use crate::store::Store;
use crate::table::Target;
use crate::tree::{WRITE, named};
use crate::tree::mounts::Spot;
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
            Target::Node(id) | Target::Fifo { node: id, .. } => {
                let spot = self.tree.mounts.opened_at(self.table.description_id(fd)?, id);
                self.link_node(spot, to)
            }
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Terminal { .. } | Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Process(_) | Target::Listener(_) | Target::Ring(_) => Err(Refusal::CrossDevice.into()),
        }
    }

    pub(crate) fn link_node(&mut self, from: Spot, to: Path<'_>) -> Answer<()> {
        let id = from.node;
        let found = match self.rules.manner {
            Manner::Xnu => {
                self.tree.linkable(id)?;
                let found = self.vacant_name(to)?;
                self.tree.permit(found.parent.node, self.own, WRITE)?;
                found
            }
            Manner::Linux => {
                let found = self.vacant_name(to)?;
                self.tree.writable(found.parent.mount)?;
                if from.mount != found.parent.mount || self.tree.is_shared(id)? != self.tree.is_shared(found.parent.node)? || self.tree.instance(id)? != self.tree.instance(found.parent.node)? {
                    return Err(Refusal::CrossDevice.into());
                }
                self.tree.enterable(found.parent.node, self.own)?;
                self.tree.linkable(id)?;
                found
            }
        };
        let name = named(found.last, Refusal::Exists)?;
        self.tree.name(found.parent.node, name.clone(), id)?;
        self.tree.tell_alone(id, Change::Attributes)?;
        self.tree.tell_entry(found.parent.node, &name, false, Entry::Created);
        Ok(())
    }
}
