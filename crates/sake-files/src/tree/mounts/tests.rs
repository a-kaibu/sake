use proptest::prelude::*;

use super::{Attached, Locking, MountFlags, MountId, Mounts, Point, Spot, first};
use crate::processes::Process;
use crate::tree::NodeId;

/// 根の繋ぎだけの表。
fn table() -> Mounts {
    Mounts::new(Attached { id: MountId::BUILT, point: Point::Top, root: NodeId(0), source: Box::default(), flags: MountFlags::default(), locked: false, pinned: MountFlags::default() })
}

/// `point` に根 `root` を繋いで、繋ぎの番号を返す。
fn attach(mounts: &mut Mounts, point: Spot, root: u64) -> MountId {
    let id = mounts.mount_id();
    mounts.attach(first(), Attached { id, point: Point::On(point), root: NodeId(root), source: Box::default(), flags: MountFlags::default(), locked: false, pinned: MountFlags::default() });
    id
}

const fn built(node: u64) -> Spot {
    Spot::built(NodeId(node))
}

proptest! {
    /// 渡った先は、繋いだ順の列を後ろから一つずつ辿る遅い数え方と同じで、`covered` を逆に辿ると元の所に戻る。
    #[test]
    fn crossing_follows_the_newest_attachment(points in proptest::collection::vec(0..4_u64, 0..8), start in 0..4_u64) {
        let mut mounts = table();
        let mut list: Vec<(Spot, Spot)> = Vec::new();
        for (root, point) in (100_u64..).zip(&points) {
            // (繋いだ先は、そのとき名前で届く所 = 渡った先)
            let reached = mounts.cross(first(), built(*point));
            let id = attach(&mut mounts, reached, root);
            list.push((reached, Spot { mount: id, node: NodeId(root) }));
        }
        let mut expected = built(start);
        while let Some(&(_, root)) = list.iter().rev().find(|(point, _)| *point == expected) {
            expected = root;
        }
        let mut at = mounts.cross(first(), built(start));
        prop_assert_eq!(at, expected);
        while let Some(point) = mounts.covered(at) {
            at = point;
        }
        prop_assert_eq!(at, built(start));
    }

    /// 写した名前空間の並びは、番号が新しく、後で外しても元に残る。
    #[test]
    fn a_copy_changes_alone(count in 1..6_u64) {
        let mut mounts = table();
        for index in 0..count {
            attach(&mut mounts, built(index), index.saturating_add(100));
        }
        let renamed = mounts.copy((first(), 7), Locking::Kept);
        mounts.enter(Process(2), 7);
        prop_assert!(mounts.empty().is_empty());
        prop_assert!(renamed.iter().all(|(old, new)| old != new));
        let Some(&(old, new)) = renamed.get(1) else { return Err(TestCaseError::fail("写した繋ぎが無い")) };
        prop_assert!(mounts.detach(7, old).is_empty());
        let removed = mounts.detach(7, new);
        prop_assert_eq!(removed.len(), 1);
        // (根の繋ぎの一つを足した数)
        prop_assert_eq!(Ok(mounts.table(7).len()), usize::try_from(count));
        prop_assert_eq!(Ok(mounts.table(first()).len()), usize::try_from(count.saturating_add(1)));
        prop_assert!(mounts.top(7) != mounts.top(first()));
        mounts.enter(Process(2), first());
        prop_assert_eq!(mounts.empty(), vec![7]);
    }
}

#[test]
fn detaching_takes_what_was_attached_inside() {
    let mut mounts = table();
    let outer = attach(&mut mounts, built(1), 100);
    // (外の繋ぎの中の節 101 に繋ぎ、その中にも繋ぐ)
    let inner = attach(&mut mounts, Spot { mount: outer, node: NodeId(101) }, 200);
    attach(&mut mounts, Spot { mount: inner, node: NodeId(201) }, 400);
    // (同じ節でも、外の繋ぎを通らない繋ぎは残る)
    attach(&mut mounts, built(101), 300);
    assert_eq!(mounts.detach(first(), outer).len(), 3);
    assert_eq!(mounts.table(first()).len(), 2);
}

#[test]
fn a_detached_root_is_remembered_until_buried() {
    let mut mounts = table();
    let id = attach(&mut mounts, built(1), 100);
    let root = Spot { mount: id, node: NodeId(100) };
    assert_eq!(mounts.covered(root), Some(built(1)));
    for attached in mounts.detach(first(), id) {
        mounts.doom(attached.id, attached.root, attached.flags);
    }
    assert_eq!((mounts.covered(root), mounts.is_root(root)), (None, true));
    mounts.buried(id);
    assert!(!mounts.is_root(root));
}
