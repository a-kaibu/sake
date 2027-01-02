//! tmpfs を繋ぐ、外す、使われなくなった所を片付ける。

use sake_ordered::BTreeMap;

use crate::directory::Directory;
use crate::notice::Change;
use crate::times::Times;
use crate::{Answer, Failure, Identity, Reading, Refusal};

use super::mounts::{Attached, MountFlags, MountId, Point, Spot};
use crate::processes::Process;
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
    pub(crate) fn mount_temporary(&mut self, point: Spot, source: &[u8], temporary: Temporary) -> Answer<()> {
        self.directory(point.node)?;
        let root = self.fresh_number()?;
        let instance = self.mounts.number();
        let body = Body::Directory(Box::new(Directory::new(root)));
        let node = Node { body, mode: temporary.mode, owner: temporary.owner, names: 1, times: Times::new(self.now), holds: 0, adoptable: false, origin: Origin::Temporary(instance), unnoted: false, attributes: BTreeMap::new() };
        self.nodes.insert(root, node);
        let space = self.mounts.space_of(self.process);
        let id = self.mounts.mount_id();
        self.attach(space, Attached { id, point: Point::On(point), root, source: source.into(), flags: temporary.flags, locked: false, pinned: MountFlags::default() });
        Ok(())
    }

    /// 節の居る tmpfs の番号。繋いだ所の外なら `None`。
    pub(crate) fn instance(&self, id: NodeId) -> Answer<Option<u32>> {
        Ok(match self.node(id)?.origin {
            Origin::Temporary(number) => Some(number),
            Origin::User | Origin::Shared | Origin::Devices | Origin::Processes | Origin::Settings | Origin::Descriptors(_) | Origin::Details(_) | Origin::NamespaceLinks | Origin::Namespaces | Origin::Threads | Origin::Thread | Origin::System => None,
        })
    }

    /// tmpfs `instance` の根。
    pub(crate) fn temporary_root(&self, instance: u32) -> Answer<&Node> {
        for root in self.mounts.roots() {
            if self.is_new_root(root) && self.instance(root)? == Some(instance) {
                return self.node(root);
            }
        }
        Err(Failure::Broken("繋いだ tmpfs の根が無い"))
    }

    /// `at` が、繋いだ所の根か。
    pub(crate) fn is_mount_root(&self, at: Spot) -> bool {
        self.mounts.is_root(at)
    }

    /// 繋ぎ `mount` を通して書き換えてよいか。
    ///
    /// # 契約
    /// - 拒む: 読み取り専用なら `Refusal::ReadOnly`
    pub(crate) fn writable(&self, mount: MountId) -> Answer<()> {
        if self.mounts.flags(mount).read_only { Err(Refusal::ReadOnly.into()) } else { Ok(()) }
    }

    /// 今の名前空間で `at` を根とする繋ぎを外せるか。`lazy` でなければ、使う者が居れば外せない。
    pub(crate) fn detachable(&self, at: Spot, lazy: bool) -> Answer<()> {
        let space = self.mounts.space_of(self.process);
        let attached = self.mounts.table(space).iter().find(|attached| attached.id == at.mount && attached.root == at.node).ok_or(Failure::Refused(Refusal::Invalid))?;
        if attached.locked || attached.point == Point::Top {
            return Err(Refusal::Invalid.into());
        }
        if !lazy && self.busy(space, at.mount) {
            return Err(Refusal::Busy.into());
        }
        Ok(())
    }

    /// 名前空間 `space` の繋ぎ `mount` を、中に繋いだ所と一緒に外す。
    pub(crate) fn unmount(&mut self, space: u32, mount: MountId) -> Answer<()> {
        let removed = self.mounts.detach(space, mount);
        self.forsake(removed)
    }

    /// 外した繋ぎの繋いだ先を使い終え、繋ぎを片付ける者に覚える。
    pub(crate) fn forsake(&mut self, removed: Vec<Attached>) -> Answer<()> {
        for attached in removed {
            if let Some(point) = attached.point.on() {
                self.release(point.node)?;
            }
            self.mounts.doom(attached.id, attached.root, attached.flags);
        }
        Ok(())
    }

    /// 移したプロセスの根と居る所を、写した繋ぎのものにする。
    pub(crate) fn follow_copy(&mut self, process: Process, renamed: &[(MountId, MountId)]) {
        for spot in [self.places.get_mut(&process), self.roots.get_mut(&process)].into_iter().flatten() {
            for &(old, new) in renamed {
                if spot.mount == old {
                    spot.mount = new;
                }
            }
        }
    }

    /// 名前を外した `id` に繋いだ所を、全ての名前空間で外す (Linux 3.18 からの `__detach_mounts`)。
    pub(super) fn uncover(&mut self, id: NodeId) -> Answer<()> {
        for (space, mount) in self.mounts.on(id) {
            self.unmount(space, mount)?;
        }
        Ok(())
    }

    /// 繋ぎ `mount` を使う者が居るか: 居る所、根、動かすプログラム、開いたもの、中に繋いだ所。
    fn busy(&self, space: u32, mount: MountId) -> bool {
        self.passes(mount) || self.mounts.table(space).iter().any(|attached| attached.point.on().is_some_and(|point| point.mount == mount))
    }

    /// 繋ぎ `mount` を通って着いた者が居るか。
    fn passes(&self, mount: MountId) -> bool {
        let held = self.places.values().chain(self.roots.values()).any(|spot| spot.mount == mount);
        let running = self.programs.values().any(|program| program.node.mount == mount);
        held || running || self.mounts.held_open().any(|held| held == mount)
    }

    /// 外した繋ぎのうち、`users` のどれも中に居らず、もう繋がっていない tmpfs は中身ごと除く。内容を捨てるファイルを返す。
    /// 通って着いた者の居なくなった繋ぎは忘れる。
    pub(crate) fn clear_detached(&mut self, users: &[NodeId]) -> Answer<Vec<NodeId>> {
        let mut used = Vec::new();
        for &node in users {
            used.extend(self.instance(node)?);
        }
        let mut attached = Vec::new();
        for one in self.mounts.all() {
            attached.extend(self.instance(one.root)?);
        }
        let mut freed = Vec::new();
        for (id, root, _) in self.mounts.doomed().to_vec() {
            // (同じ根の外した繋ぎを、前の回で片付けた)
            if !self.has(root) {
                continue;
            }
            match self.instance(root)? {
                // (どこにも繋がっていない tmpfs は、中に居る者が居なくなれば消える)
                Some(instance) if !attached.contains(&instance) => {
                    if !used.contains(&instance) {
                        self.raze(root, &mut freed)?;
                    }
                }
                Some(_) | None => {
                    if !self.passes(id) {
                        self.mounts.buried(id);
                        freed.extend(self.release(root)?);
                    }
                }
            }
        }
        Ok(freed)
    }

    /// 誰も居ない所の根 `root` を、中身ごと除く。内容を捨てるファイルを `freed` に足す。
    fn raze(&mut self, root: NodeId, freed: &mut Vec<NodeId>) -> Answer<()> {
        self.empty(root, freed)?;
        self.tell_alone(root, Change::Destroyed)?;
        self.nodes.remove(&root);
        self.mounts.razed(root);
        Ok(())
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

    /// 繋いだ tmpfs の根の全て (名前の代わりに、繋ぎの表が持つ)。
    pub(super) fn mounted_roots(&self) -> Vec<NodeId> {
        let mut roots = Vec::new();
        for root in self.mounts.roots().chain(self.volume_roots()) {
            if self.is_new_root(root) && !roots.contains(&root) {
                roots.push(root);
            }
        }
        roots
    }

    /// `node` が、名前の木に繋がっていない、tmpfs の根か。
    pub(super) fn is_new_root(&self, node: NodeId) -> bool {
        node != Tree::ROOT && matches!(self.node(node).map(|node| &node.body), Ok(Body::Directory(directory)) if directory.parent == node)
    }

    /// ディレクトリ `id` から `..` をたどると、木の根か tmpfs の根に着くか。
    pub(super) fn hangs(&self, id: NodeId) -> Answer<bool> {
        let mut at = id;
        while at != Tree::ROOT && !self.is_new_root(at) {
            let parent = self.directory(at)?.parent;
            if parent == at {
                return Ok(false);
            }
            at = parent;
        }
        Ok(true)
    }
}
