use proptest::prelude::*;

use super::{Attached, Locking, MountFlags, Mounts, first};
use crate::processes::Process;
use crate::tree::NodeId;

fn attached(point: u64, root: u64) -> Attached {
    Attached { point: NodeId(point), root: NodeId(root), source: Box::default(), flags: MountFlags::default(), locked: false }
}

proptest! {
    /// 渡った先は、繋いだ順の列を後ろから一つずつ辿る遅い数え方と同じで、`covered` を逆に辿ると元の節に戻る。
    #[test]
    fn crossing_follows_the_newest_attachment(points in proptest::collection::vec(0..4_u64, 0..8), start in 0..4_u64) {
        let mut mounts = Mounts::default();
        let mut list: Vec<(u64, u64)> = Vec::new();
        for (root, point) in (100_u64..).zip(&points) {
            // (繋いだ先は、そのとき名前で届く所 = 渡った先)
            let reached = mounts.cross(first(), NodeId(*point));
            mounts.attach(first(), attached(reached.0, root));
            list.push((reached.0, root));
        }
        let mut expected = start;
        while let Some(&(_, root)) = list.iter().rev().find(|(point, _)| *point == expected) {
            expected = root;
        }
        let mut at = mounts.cross(first(), NodeId(start));
        prop_assert_eq!(at, NodeId(expected));
        while let Some(point) = mounts.covered(first(), at) {
            at = point;
        }
        prop_assert_eq!(at, NodeId(start));
    }

    /// 写した名前空間の並びは、後で外しても元に残る。
    #[test]
    fn a_copy_changes_alone(count in 1..6_u64) {
        let mut mounts = Mounts::default();
        for index in 0..count {
            mounts.attach(first(), attached(index, index.saturating_add(100)));
        }
        mounts.copy((first(), 7), Locking::Kept);
        mounts.enter(Process(2), 7);
        prop_assert!(mounts.empty().is_empty());
        let removed = mounts.detach(7, NodeId(100), &|_, _| false);
        prop_assert_eq!(removed.len(), 1);
        prop_assert_eq!(Ok(mounts.table(7).len()), usize::try_from(count.saturating_sub(1)));
        prop_assert_eq!(Ok(mounts.table(first()).len()), usize::try_from(count));
        prop_assert!(mounts.is_root(NodeId(100)));
        mounts.enter(Process(2), first());
        prop_assert_eq!(mounts.empty(), vec![7]);
    }
}

#[test]
fn detaching_takes_what_was_attached_inside() {
    let mut mounts = Mounts::default();
    mounts.attach(first(), attached(1, 100));
    // (100 の所の中の節 101 に繋ぐ)
    mounts.attach(first(), attached(101, 200));
    mounts.attach(first(), attached(2, 300));
    let removed = mounts.detach(first(), NodeId(100), &|point, root| point == NodeId(101) && root == NodeId(100));
    assert_eq!(removed.len(), 2);
    assert_eq!(mounts.table(first()).len(), 1);
}
