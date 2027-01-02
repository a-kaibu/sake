//! 繋いだ所の表。名前空間ごとの並びと、プロセスの属する名前空間。
//!
//! どの名前空間の並びにも根の繋ぎ ([`Point::Top`]) が一つあり、他はどこかの上 ([`Point::On`]) に繋いである。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::namespace::{Namespace, Space};
use crate::processes::Process;

use super::NodeId;
pub(crate) use super::spot::{MountId, Point, Spot};

/// 一つの繋ぎ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Attached {
    /// 繋ぎの番号。
    pub(crate) id: MountId,
    /// 繋いだ先。
    pub(crate) point: Point,
    /// 繋いだ所の根。
    pub(crate) root: NodeId,
    /// `mount` の呼び出しが渡した、繋いだものの名前。
    pub(crate) source: Box<[u8]>,
    /// 繋ぎの設定。
    pub(crate) flags: MountFlags,
    /// より弱い利用者の名前空間に写した繋ぎで、外せない (Linux の `MNT_LOCKED`)。
    pub(crate) locked: bool,
    /// より弱い利用者の名前空間に写したときに付いていて、外せない旗 (Linux の `MNT_LOCK_*`)。
    pub(crate) pinned: MountFlags,
}

/// 繋ぎごとの設定。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MountFlags {
    /// 実行で持ち主にならない (`MS_NOSUID`)。
    pub nosuid: bool,
    /// 装置を開けない (`MS_NODEV`)。
    pub nodev: bool,
    /// 実行できない (`MS_NOEXEC`)。
    pub noexec: bool,
    /// 書き換えられない (`MS_RDONLY`)。
    pub read_only: bool,
}

impl MountFlags {
    /// どちらかにある旗の全て。
    pub(crate) const fn with(self, other: MountFlags) -> MountFlags {
        MountFlags { nosuid: self.nosuid || other.nosuid, nodev: self.nodev || other.nodev, noexec: self.noexec || other.noexec, read_only: self.read_only || other.read_only }
    }

    /// `other` の旗がどれも有るか。
    pub(crate) const fn keeps(self, other: MountFlags) -> bool {
        (self.nosuid || !other.nosuid) && (self.nodev || !other.nodev) && (self.noexec || !other.noexec) && (self.read_only || !other.read_only)
    }
}

/// 写した繋ぎを外せるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locking {
    /// 同じ利用者の名前空間の中の写し。
    Kept,
    /// より弱い利用者の名前空間への写し。
    Locked,
}

/// 繋いだ所の表。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mounts {
    /// 名前空間ごとの、繋いだ順の並び。
    spaces: BTreeMap<u32, Vec<Attached>>,
    /// 始めの名前空間の他にいるプロセス。
    members: BTreeMap<Process, u32>,
    /// 開いたものを引いた繋ぎ。起動のときからある木のものは覚えない。
    openings: BTreeMap<u64, MountId>,
    /// どこにも繋がっていないが、まだ使う者の居る繋ぎの番号と根。
    doomed: Vec<(MountId, NodeId, MountFlags)>,
    /// 今までに作った所の数。
    made: u32,
}

/// 始めの名前空間の番号。
pub(crate) const fn first() -> u32 {
    Namespace::initial(Space::Mount).number
}

impl Mounts {
    /// 始めの名前空間に根の繋ぎ `top` だけがある表。
    pub(crate) fn new(top: Attached) -> Mounts {
        Mounts { spaces: BTreeMap::from([(first(), vec![top])]), members: BTreeMap::new(), openings: BTreeMap::new(), doomed: Vec::new(), made: 0 }
    }

    /// プロセス `process` の名前空間。
    pub(crate) fn space_of(&self, process: Process) -> u32 {
        match self.members.get(&process) {
            Some(&space) => space,
            None => first(),
        }
    }

    /// プロセス `process` を名前空間 `space` に入れる。
    pub(crate) fn enter(&mut self, process: Process, space: u32) {
        if space == first() {
            self.members.remove(&process);
        } else {
            self.members.insert(process, space);
        }
    }

    /// 名前空間 `space` の並び。
    pub(crate) fn table(&self, space: u32) -> &[Attached] {
        self.spaces.get(&space).map(Vec::as_slice).absent(Absent::NotFound, &[])
    }

    /// `at` に重ねて繋いだ所を上まで渡る。何も繋いでいなければ `at`。
    pub(crate) fn cross(&self, space: u32, at: Spot) -> Spot {
        let mut at = at;
        while let Some(attached) = self.table(space).iter().rev().find(|attached| attached.point == Point::On(at)) {
            at = Spot { mount: attached.id, node: attached.root };
        }
        at
    }

    /// `at` がどこかの上に繋いだ所の根なら、繋いだ先。
    pub(crate) fn covered(&self, at: Spot) -> Option<Spot> {
        self.rooted_at(at).and_then(|attached| attached.point.on())
    }

    /// `at` を根とする繋ぎ。名前空間をまたいで探す (繋ぎの番号は一つずつ違う)。
    fn rooted_at(&self, at: Spot) -> Option<&Attached> {
        self.spaces.values().flatten().find(|attached| attached.id == at.mount && attached.root == at.node)
    }

    /// `at` が、繋いだ所か、外されて使う者を待つ所の根か。
    pub(crate) fn is_root(&self, at: Spot) -> bool {
        self.rooted_at(at).is_some() || self.doomed.iter().any(|&(id, root, _)| (id, root) == (at.mount, at.node))
    }

    /// 全ての繋ぎと、外して使う者を待つ繋ぎの根。
    pub(crate) fn roots(&self) -> impl Iterator<Item = NodeId> {
        self.spaces.values().flatten().map(|attached| attached.root).chain(self.doomed.iter().map(|&(_, root, _)| root))
    }

    /// 次の tmpfs の番号。
    pub(crate) const fn number(&mut self) -> u32 {
        self.made = self.made.saturating_add(1);
        self.made
    }

    /// 次の繋ぎの番号。
    pub(crate) const fn mount_id(&mut self) -> MountId {
        MountId(self.number())
    }

    /// `space` の繋ぎ `id` を `point` に移し、外せない印を `locked` にする。
    pub(crate) fn move_to(&mut self, space: u32, id: MountId, point: Point, locked: bool) {
        if let Some(attached) = self.spaces.get_mut(&space).into_iter().flatten().find(|attached| attached.id == id) {
            (attached.point, attached.locked) = (point, locked);
        }
    }

    /// 繋ぎ `id` の旗。外して使う者を待つ繋ぎは、外したときのまま。
    pub(crate) fn flags(&self, id: MountId) -> MountFlags {
        let attached = self.spaces.values().flatten().find(|attached| attached.id == id).map(|attached| attached.flags);
        let doomed = self.doomed.iter().find(|&&(waiting, _, _)| waiting == id).map(|&(_, _, flags)| flags);
        attached.or(doomed).absent(Absent::NotFound, MountFlags::default())
    }

    /// `space` の繋ぎ `id` の旗を `flags` にする。
    pub(crate) fn reflag(&mut self, space: u32, id: MountId, flags: MountFlags) {
        if let Some(attached) = self.spaces.get_mut(&space).into_iter().flatten().find(|attached| attached.id == id) {
            attached.flags = flags;
        }
    }

    /// `space` に繋ぎを足す。
    pub(crate) fn attach(&mut self, space: u32, attached: Attached) {
        self.spaces.entry(space).or_default().push(attached);
    }

    /// `space` から、繋ぎ `id` と、その中に繋いだ繋ぎを外す。外した繋ぎを返す。
    pub(crate) fn detach(&mut self, space: u32, id: MountId) -> Vec<Attached> {
        let mut removed = Vec::new();
        let Some(table) = self.spaces.get_mut(&space) else { return removed };
        let mut gone = vec![id];
        let mut index = 0;
        while let Some(attached) = table.get(index) {
            if gone.contains(&attached.id) || attached.point.on().is_some_and(|point| gone.contains(&point.mount)) {
                gone.push(attached.id);
                removed.push(table.remove(index));
                // (中に繋いだ繋ぎが、前に並んでいることがある)
                index = 0;
            } else {
                index = usize::saturating_add(index, 1);
            }
        }
        removed
    }

    /// 名前を外した `point` に繋いだ繋ぎを、全ての名前空間で探す。(名前空間, 繋ぎ) の並び。
    pub(crate) fn on(&self, point: NodeId) -> Vec<(u32, MountId)> {
        let mut found = Vec::new();
        for (&space, table) in &self.spaces {
            for attached in table {
                if attached.point.on().is_some_and(|spot| spot.node == point) {
                    found.push((space, attached.id));
                }
            }
        }
        found
    }

    /// 開いたもの `description` を、繋ぎ `mount` を通って引いた。
    pub(crate) fn opened(&mut self, description: u64, mount: MountId) {
        if mount != MountId::BUILT {
            self.openings.insert(description, mount);
        }
    }

    /// 開いたもの `description` の指す `node` の所。
    pub(crate) fn opened_at(&self, description: u64, node: NodeId) -> Spot {
        match self.openings.get(&description) {
            Some(&mount) => Spot { mount, node },
            None => Spot::built(node),
        }
    }

    /// 開いたもの `description` が無くなった。
    pub(crate) fn closed(&mut self, description: u64) {
        self.openings.remove(&description);
    }

    /// 開いたものの居る繋ぎ。
    pub(crate) fn held_open(&self) -> impl Iterator<Item = MountId> {
        self.openings.values().copied()
    }

    /// `from` の並びを写して、新しい名前空間 `to` にする。`locking` なら、写した繋ぎは外せない。(前の番号, 写しの番号) の並びを返す。
    pub(crate) fn copy(&mut self, (from, to): (u32, u32), locking: Locking) -> Vec<(MountId, MountId)> {
        let mut table = self.table(from).to_vec();
        let mut renamed = Vec::new();
        for attached in &mut table {
            let id = self.mount_id();
            renamed.push((attached.id, id));
            attached.id = id;
            attached.locked |= locking == Locking::Locked;
            if locking == Locking::Locked {
                attached.pinned = attached.pinned.with(attached.flags);
            }
        }
        for attached in &mut table {
            for &(old, new) in &renamed {
                attached.point.renamed(old, new);
            }
        }
        self.spaces.insert(to, table);
        renamed
    }

    /// 居るプロセスのない名前空間の番号。
    pub(crate) fn empty(&self) -> Vec<u32> {
        self.spaces.keys().copied().filter(|&space| space != first() && !self.members.values().any(|&member| member == space)).collect()
    }

    /// 名前空間 `space` の並びを除いて返す。
    pub(crate) fn dissolve(&mut self, space: u32) -> Vec<Attached> {
        self.spaces.remove(&space).absent(Absent::NotFound, Vec::new())
    }

    /// 外した繋ぎを、使う者が居なくなるまで覚える。
    pub(crate) fn doom(&mut self, id: MountId, root: NodeId, flags: MountFlags) {
        self.doomed.push((id, root, flags));
    }

    /// 使う者を待っている繋ぎの番号と根。
    pub(crate) fn doomed(&self) -> &[(MountId, NodeId, MountFlags)] {
        &self.doomed
    }

    /// 外した繋ぎ `id` を忘れる。
    pub(crate) fn buried(&mut self, id: MountId) {
        self.doomed.retain(|&(waiting, _, _)| waiting != id);
    }

    /// 根が `root` の、外した繋ぎを全て忘れる (根を除いた)。
    pub(crate) fn razed(&mut self, root: NodeId) {
        self.doomed.retain(|&(_, waiting, _)| waiting != root);
    }

    /// 全ての繋ぎの、先と根。
    pub(crate) fn all(&self) -> impl Iterator<Item = &Attached> {
        self.spaces.values().flatten()
    }
}

#[cfg(test)]
mod tests;
