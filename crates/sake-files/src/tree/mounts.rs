//! 繋いだ所の表。名前空間ごとの並びと、プロセスの属する名前空間。
//!
//! 起動のときからある所 (`/proc`、`/dev` など) は木にそのまま置いてあり、ここには後から繋いだ所だけがある。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::namespace::{Namespace, Space};
use crate::processes::Process;

use super::NodeId;

/// 一つの繋ぎ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Attached {
    /// 繋いだ先のディレクトリ。
    pub(crate) point: NodeId,
    /// 繋いだ所の根。
    pub(crate) root: NodeId,
    /// `mount` の呼び出しが渡した、繋いだものの名前。
    pub(crate) source: Box<[u8]>,
    /// 繋ぎの設定。
    pub(crate) flags: MountFlags,
    /// より弱い利用者の名前空間に写した繋ぎで、外せない (Linux の `MNT_LOCKED`)。
    pub(crate) locked: bool,
}

/// 繋ぎごとの設定。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MountFlags {
    /// 実行で持ち主にならない (`MS_NOSUID`)。
    pub nosuid: bool,
    /// 装置を開けない (`MS_NODEV`)。
    pub nodev: bool,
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
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(crate) struct Mounts {
    /// 名前空間ごとの、繋いだ順の並び。
    spaces: BTreeMap<u32, Vec<Attached>>,
    /// 始めの名前空間の他にいるプロセス。
    members: BTreeMap<Process, u32>,
    /// 開いたものを引いたときの名前空間。
    openings: BTreeMap<u64, u32>,
    /// どこにも繋がっていないが、まだ使う者の居る所の根。
    doomed: Vec<NodeId>,
    /// 今までに作った所の数。
    made: u32,
}

/// 始めの名前空間の番号。
pub(crate) const fn first() -> u32 {
    Namespace::initial(Space::Mount).number
}

impl Mounts {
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
    pub(crate) fn cross(&self, space: u32, at: NodeId) -> NodeId {
        let mut at = at;
        while let Some(attached) = self.table(space).iter().rev().find(|attached| attached.point == at) {
            at = attached.root;
        }
        at
    }

    /// `root` が繋いだ所の根なら、繋いだ先。
    pub(crate) fn covered(&self, space: u32, root: NodeId) -> Option<NodeId> {
        self.table(space).iter().find(|attached| attached.root == root).map(|attached| attached.point)
    }

    /// `node` が、どれかの名前空間で繋いだ所の根か、使う者を待っている根か。
    pub(crate) fn is_root(&self, node: NodeId) -> bool {
        self.doomed.contains(&node) || self.spaces.values().flatten().any(|attached| attached.root == node)
    }

    /// 次の番号。
    pub(crate) const fn number(&mut self) -> u32 {
        self.made = self.made.saturating_add(1);
        self.made
    }

    /// `space` に繋ぎを足す。
    pub(crate) fn attach(&mut self, space: u32, attached: Attached) {
        self.spaces.entry(space).or_default().push(attached);
    }

    /// `space` から、根が `root` の繋ぎと、その中に繋いだ繋ぎを外す。`within` は、(中に繋いだ繋ぎの根, その繋いだ先のある所の根) の並び。外した繋ぎを返す。
    pub(crate) fn detach(&mut self, space: u32, root: NodeId, within: &[(NodeId, NodeId)]) -> Vec<Attached> {
        let mut removed = Vec::new();
        let mut roots = vec![root];
        let mut at = 0;
        while let Some(&outer) = roots.get(at) {
            for &(inner, under) in within {
                if under == outer && !roots.contains(&inner) {
                    roots.push(inner);
                }
            }
            at = usize::saturating_add(at, 1);
        }
        let Some(table) = self.spaces.get_mut(&space) else { return removed };
        let mut index = 0;
        while let Some(attached) = table.get(index) {
            if roots.contains(&attached.root) {
                removed.push(table.remove(index));
            } else {
                index = usize::saturating_add(index, 1);
            }
        }
        removed
    }

    /// 名前を外した `point` に繋いだ繋ぎを、全ての名前空間で探す。(名前空間, 根) の並び。
    pub(crate) fn on(&self, point: NodeId) -> Vec<(u32, NodeId)> {
        let mut found = Vec::new();
        for (&space, table) in &self.spaces {
            for attached in table {
                if attached.point == point {
                    found.push((space, attached.root));
                }
            }
        }
        found
    }

    /// 開いたもの `description` を、名前空間 `space` で引いた。
    pub(crate) fn opened(&mut self, description: u64, space: u32) {
        if space != first() {
            self.openings.insert(description, space);
        }
    }

    /// 開いたもの `description` を引いた名前空間。
    pub(crate) fn opened_in(&self, description: u64) -> u32 {
        match self.openings.get(&description) {
            Some(&space) => space,
            None => first(),
        }
    }

    /// 開いたもの `description` が無くなった。
    pub(crate) fn closed(&mut self, description: u64) {
        self.openings.remove(&description);
    }

    /// `from` の並びを写して、新しい名前空間 `to` にする。`locking` なら、写した繋ぎは外せない。
    pub(crate) fn copy(&mut self, (from, to): (u32, u32), locking: Locking) {
        let mut table = self.table(from).to_vec();
        for attached in &mut table {
            attached.locked |= locking == Locking::Locked;
        }
        self.spaces.insert(to, table);
    }

    /// 居るプロセスのない名前空間の番号。
    pub(crate) fn empty(&self) -> Vec<u32> {
        self.spaces.keys().copied().filter(|&space| space != first() && !self.members.values().any(|&member| member == space)).collect()
    }

    /// 名前空間 `space` の並びを除いて返す。
    pub(crate) fn dissolve(&mut self, space: u32) -> Vec<Attached> {
        self.spaces.remove(&space).absent(Absent::NotFound, Vec::new())
    }

    /// 繋ぎの無くなった根を、使う者が居なくなるまで覚える。
    pub(crate) fn doom(&mut self, root: NodeId) {
        if !self.is_root(root) {
            self.doomed.push(root);
        }
    }

    /// 使う者を待っている根。
    pub(crate) fn doomed(&self) -> &[NodeId] {
        &self.doomed
    }

    /// `root` を片付けた。
    pub(crate) fn buried(&mut self, root: NodeId) {
        self.doomed.retain(|&waiting| waiting != root);
    }

    /// 全ての繋ぎの、先と根。
    pub(crate) fn all(&self) -> impl Iterator<Item = &Attached> {
        self.spaces.values().flatten()
    }
}

#[cfg(test)]
mod tests;
