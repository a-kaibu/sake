//! 名前空間の根の繋ぎと、その差し替え (`pivot_root`)。

use sake_num::{Absent, OrAbsent as _};

use crate::processes::Process;
use crate::{Answer, Refusal};

use super::mounts::{Attached, Mounts, Point, Spot};
use super::{NodeId, Tree};

impl Mounts {
    /// 名前空間 `space` の根の繋ぎの根。
    pub(crate) fn top(&self, space: u32) -> Spot {
        let top = self.table(space).iter().find(|attached| attached.point == Point::Top);
        top.map(|attached| Spot { mount: attached.id, node: attached.root }).absent(Absent::NotFound, Spot::ROOT)
    }
}

impl Tree {
    /// 今の名前空間で、繋ぎ `new` を今の根の繋ぎの所に置き、今の根の繋ぎを `old` に移す。放して捨てる内容を返す。
    pub(crate) fn pivot(&mut self, new: Spot, old: Spot) -> Answer<Vec<NodeId>> {
        let (space, root) = (self.mounts.space_of(self.process), self.root());
        let find = |spot: Spot| self.mounts.table(space).iter().find(|attached| attached.id == spot.mount).cloned().ok_or(Refusal::Invalid);
        let (root_mount, new_mount): (Attached, Attached) = (find(root)?, find(new)?);
        find(old)?;
        if new_mount.locked {
            return Err(Refusal::Invalid.into());
        }
        if !self.is_named(new.node) {
            return Err(Refusal::NoEntry.into());
        }
        if new.mount == root.mount || old.mount == root.mount {
            return Err(Refusal::Busy.into());
        }
        if root.node != root_mount.root || new.node != new_mount.root || new_mount.point == Point::Top {
            return Err(Refusal::Invalid.into());
        }
        if !self.within(old, new)? || !self.within(new, root)? {
            return Err(Refusal::Invalid.into());
        }
        // (新しい根は今の根のあった所に、今の根は `old` に。外せない印は今の根の場所に付いたままにする)
        self.hold(old.node);
        let mut freed = Vec::new();
        if let Some(point) = new_mount.point.on() {
            freed.extend(self.release(point.node)?);
        }
        self.mounts.move_to(space, new.mount, root_mount.point, root_mount.locked);
        self.mounts.move_to(space, root.mount, Point::On(old), false);
        freed.extend(self.follow_root(root, new)?);
        Ok(freed)
    }

    /// 根か居る所が `from` のプロセスを `to` に移す (Linux の `chroot_fs_refs`)。放して捨てる内容を返す。
    fn follow_root(&mut self, from: Spot, to: Spot) -> Answer<Vec<NodeId>> {
        let (mut standing, mut rooted): (Vec<Process>, Vec<Process>) = (Vec::new(), Vec::new());
        for (&process, &place) in &self.places {
            if place == from {
                standing.push(process);
            }
        }
        for (&process, &root) in &self.roots {
            if root == from {
                rooted.push(process);
            }
        }
        let mut freed = Vec::new();
        for process in standing {
            freed.extend(self.stand(process, Some(to))?);
        }
        for process in rooted {
            freed.extend(self.root_at(process, Some(to))?);
        }
        Ok(freed)
    }
}
