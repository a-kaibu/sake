//! tmpfs を繋ぐ、外す、使われなくなった所を片付ける。

use sake_ordered::BTreeMap;

use crate::directory::Directory;
use crate::notice::Change;
use crate::times::Times;
use crate::{Answer, Failure, Identity, Mounted, Reading, Refusal};

use super::mounts::{Attached, MountFlags};
use super::node::{Body, Node, Origin};
use super::{NodeId, Tree};

/// 新しい tmpfs の根の持ち主と権限。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Temporary {
    /// 根の持ち主。
    pub owner: Identity,
    /// 根の権限。
    pub mode: u16,
    /// 繋ぎの設定。
    pub flags: MountFlags,
}

impl Tree {
    /// ディレクトリ `point` に、空の tmpfs を繋ぐ。`source` は繋いだものの名前。
    pub(crate) fn mount_temporary(&mut self, point: NodeId, source: &[u8], temporary: Temporary) -> Answer<()> {
        self.directory(point)?;
        let root = self.fresh_number()?;
        let instance = self.mounts.number();
        let body = Body::Directory(Box::new(Directory::new(root)));
        let node = Node { body, mode: temporary.mode, owner: temporary.owner, names: 1, times: Times::new(self.now), holds: 0, adoptable: false, origin: Origin::Temporary(instance), unnoted: false, attributes: BTreeMap::new() };
        self.nodes.insert(root, node);
        self.hold(point);
        let space = self.mounts.space_of(self.process);
        self.mounts.attach(space, Attached { point, root, source: source.into(), flags: temporary.flags, locked: false });
        Ok(())
    }

    /// 節の居る tmpfs の番号。繋いだ所の外なら `None`。
    pub(crate) fn instance(&self, id: NodeId) -> Answer<Option<u32>> {
        Ok(match self.node(id)?.origin {
            Origin::Temporary(number) => Some(number),
            Origin::User | Origin::Shared | Origin::Devices | Origin::Processes | Origin::Settings | Origin::Descriptors(_) | Origin::Details(_) | Origin::NamespaceLinks | Origin::Namespaces | Origin::Threads | Origin::Thread | Origin::System => None,
        })
    }

    /// `id` が、今の名前空間の繋いだ所の根か。
    pub(crate) fn is_mount_root(&self, id: NodeId) -> Answer<bool> {
        if id == Tree::ROOT || self.mounts.covered(self.mounts.space_of(self.process), id).is_some() {
            return Ok(true);
        }
        // (起動のときからある所は、作った者の分けが親と違う)
        let node = self.node(id)?;
        let Body::Directory(directory) = &node.body else { return Ok(false) };
        Ok(directory.parent != id && Mounted::holding(node) != Mounted::holding(self.node(directory.parent)?))
    }

    /// 今の名前空間で `root` に繋いだ所を外せるか。`lazy` でなければ、使う者が居れば外せない。
    pub(crate) fn detachable(&self, root: NodeId, lazy: bool) -> Answer<()> {
        let space = self.mounts.space_of(self.process);
        let attached = self.mounts.table(space).iter().find(|attached| attached.root == root).ok_or(Failure::Refused(Refusal::Invalid))?;
        if attached.locked {
            return Err(Refusal::Invalid.into());
        }
        if !lazy && self.busy(space, root)? {
            return Err(Refusal::Busy.into());
        }
        Ok(())
    }

    /// 名前空間 `space` の `root` の繋ぎを、中に繋いだ所と一緒に外す。
    pub(crate) fn unmount(&mut self, space: u32, root: NodeId) -> Answer<()> {
        let within = self.nesting(space)?;
        let removed = self.mounts.detach(space, root, &within);
        self.forsake(removed)
    }

    /// 名前空間 `space` の、他の繋いだ所の中に繋いだ繋ぎの (根, 外の根)。
    fn nesting(&self, space: u32) -> Answer<Vec<(NodeId, NodeId)>> {
        let mut within = Vec::new();
        for inner in self.mounts.table(space) {
            let Some(point) = self.instance(inner.point)? else { continue };
            for outer in self.mounts.table(space) {
                if self.instance(outer.root)? == Some(point) {
                    within.push((inner.root, outer.root));
                }
            }
        }
        Ok(within)
    }

    /// 外した繋ぎの繋いだ先を使い終え、繋ぎの無くなった根を片付ける者に覚える。
    pub(crate) fn forsake(&mut self, removed: Vec<Attached>) -> Answer<()> {
        for attached in removed {
            self.release(attached.point)?;
            self.mounts.doom(attached.root);
        }
        Ok(())
    }

    /// 名前を外した `id` に繋いだ所を、全ての名前空間で外す (Linux 3.18 からの `__detach_mounts`)。
    pub(super) fn uncover(&mut self, id: NodeId) -> Answer<()> {
        for (space, root) in self.mounts.on(id) {
            self.unmount(space, root)?;
        }
        Ok(())
    }

    /// `space` の `root` の繋ぎを使う者が居るか: 居る所、根、動かすプログラム、開いたもの、中に繋いだ所。
    fn busy(&self, space: u32, root: NodeId) -> Answer<bool> {
        let Some(instance) = self.instance(root)? else { return Ok(false) };
        let mut used: Vec<NodeId> = Vec::new();
        for (&process, &node) in &self.places {
            if self.mounts.space_of(process) == space {
                used.push(node);
            }
        }
        for (&process, &node) in &self.roots {
            if self.mounts.space_of(process) == space {
                used.push(node);
            }
        }
        for (&process, program) in &self.programs {
            if self.mounts.space_of(process) == space {
                used.push(program.node);
            }
        }
        for (&description, program) in &self.openings {
            if self.mounts.opened_in(description) == space {
                used.push(program.node);
            }
        }
        for attached in self.mounts.table(space) {
            used.push(attached.point);
        }
        for node in used {
            if self.instance(node)? == Some(instance) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// 繋ぎの無くなった所のうち、`users` のどれも中に居ないもの。
    pub(crate) fn abandoned(&self, users: &[NodeId]) -> Answer<Vec<NodeId>> {
        let mut used = Vec::new();
        for &node in users {
            used.extend(self.instance(node)?);
        }
        let mut abandoned = Vec::new();
        for &root in self.mounts.doomed() {
            if self.instance(root)?.is_some_and(|instance| !used.contains(&instance)) {
                abandoned.push(root);
            }
        }
        Ok(abandoned)
    }

    /// 誰も居ない所の根 `root` を、中身ごと除く。内容を捨てるファイルを返す。
    pub(crate) fn raze(&mut self, root: NodeId) -> Answer<Vec<NodeId>> {
        let mut freed = Vec::new();
        self.empty(root, &mut freed)?;
        self.tell_alone(root, Change::Destroyed)?;
        self.nodes.remove(&root);
        self.mounts.buried(root);
        Ok(freed)
    }

    fn empty(&mut self, directory: NodeId, freed: &mut Vec<NodeId>) -> Answer<()> {
        let names: Vec<_> = self.directory(directory)?.hashed().into_iter().map(|((_, name), node)| (name.clone(), node)).collect();
        for (name, node) in names {
            if self.is_directory(node)? {
                self.empty(node, freed)?;
            }
            freed.extend(self.unname(directory, &name, Reading::Relative)?);
        }
        Ok(())
    }

    /// 繋いだ所の根の全て。
    pub(super) fn mounted_roots(&self) -> Vec<NodeId> {
        let mut roots: Vec<NodeId> = self.mounts.all().map(|attached| attached.root).collect();
        roots.extend_from_slice(self.mounts.doomed());
        roots
    }

    /// ディレクトリ `id` から `..` をたどると、木の根か繋いだ所の根に着くか。
    pub(super) fn hangs(&self, id: NodeId) -> Answer<bool> {
        let mut at = id;
        while at != Tree::ROOT && !self.mounts.is_root(at) {
            let parent = self.directory(at)?.parent;
            if parent == at {
                return Ok(false);
            }
            at = parent;
        }
        Ok(true)
    }
}
