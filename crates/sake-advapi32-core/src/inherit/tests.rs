//! 継承の性質の試験と、Windows で測った並び (guest/namedsec.golden の created)。

use proptest::prelude::*;

use super::{Above, Ace, Opened, CONTAINERS, INHERIT_ONLY, INHERITED, Inheriting, NO_PROPAGATE, Node, OBJECTS, Owners, Parts, Protection, Record, inherited, listed, settled};

const USER: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 5, 7, 0, 0, 0];
const NONE: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 5, 9, 0, 0, 0];
const EVERYONE: &[u8] = &[1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0];
const OWNERS: Owners<'static> = Owners { owner: USER, group: NONE };

fn ace(flags: u8, mask: u32, sid: &[u8]) -> Ace {
    Ace { kind: 0, flags, mask, sid: sid.to_vec() }
}

fn shape(aces: &[Ace]) -> Vec<(u8, u32, Vec<u8>)> {
    aces.iter().map(|ace| (ace.flags, ace.mask, ace.sid.clone())).collect()
}

fn given() -> Vec<Ace> {
    vec![
        ace(OBJECTS, 0x0012_0089, EVERYONE),
        ace(OBJECTS | CONTAINERS | INHERIT_ONLY, 0x1000_0000, super::CREATOR_OWNER),
        ace(OBJECTS | NO_PROPAGATE, 0x4000_0000, EVERYONE),
        ace(CONTAINERS | NO_PROPAGATE, 0x2000_0000, EVERYONE),
    ]
}

#[test]
fn a_folder_splits_generic_entries_when_they_are_set() {
    let placed = settled(&given(), Node::Folder, OWNERS).expect("測った形");
    let wanted = [
        ace(OBJECTS, 0x0012_0089, EVERYONE),
        ace(OBJECTS | CONTAINERS | INHERIT_ONLY, 0x1000_0000, super::CREATOR_OWNER),
        ace(0, 0x0012_0116, EVERYONE),
        ace(OBJECTS | NO_PROPAGATE | INHERIT_ONLY, 0x4000_0000, EVERYONE),
        ace(0, 0x0012_00A0, EVERYONE),
        ace(CONTAINERS | NO_PROPAGATE | INHERIT_ONLY, 0x2000_0000, EVERYONE),
    ];
    assert_eq!(shape(&placed), shape(&wanted));
}

#[test]
fn children_receive_what_windows_gives() {
    let parent = settled(&given(), Node::Folder, OWNERS).expect("測った形");
    let folder = [
        ace(INHERITED | OBJECTS | INHERIT_ONLY, 0x0012_0089, EVERYONE),
        ace(INHERITED, 0x001F_01FF, USER),
        ace(INHERITED | OBJECTS | CONTAINERS | INHERIT_ONLY, 0x1000_0000, super::CREATOR_OWNER),
        ace(INHERITED, 0x0012_00A0, EVERYONE),
    ];
    assert_eq!(shape(&inherited(&parent, Node::Folder, OWNERS)), shape(&folder));
    let file = [ace(INHERITED, 0x0012_0089, EVERYONE), ace(INHERITED, 0x001F_01FF, USER), ace(INHERITED, 0x0012_0116, EVERYONE)];
    assert_eq!(shape(&inherited(&parent, Node::File, OWNERS)), shape(&file));
}

fn any_ace() -> impl Strategy<Value = Ace> {
    let sid = prop::sample::select(vec![USER, EVERYONE, super::CREATOR_OWNER, super::CREATOR_GROUP]);
    (0u8..2, 0u8..32, any::<u32>(), sid).prop_map(|(kind, flags, mask, sid)| Ace { kind, flags, mask, sid: sid.to_vec() })
}

fn node() -> impl Strategy<Value = Node> {
    prop_oneof![Just(Node::File), Just(Node::Folder)]
}

proptest! {
    #[test]
    fn what_takes_effect_names_no_generic_right_and_no_creator(parent in prop::collection::vec(any_ace(), 0..8), node in node()) {
        for ace in inherited(&parent, node, OWNERS) {
            prop_assert!(ace.flags & INHERITED != 0);
            if ace.flags & INHERIT_ONLY == 0 {
                prop_assert!(!ace.translates());
            }
            if node == Node::File {
                prop_assert_eq!(ace.flags, INHERITED);
            }
        }
    }

    #[test]
    fn setting_what_was_placed_changes_nothing(given in prop::collection::vec(any_ace(), 0..8), node in node()) {
        if let Some(placed) = settled(&given, node, OWNERS) {
            prop_assert!(placed.iter().all(|ace| ace.flags & INHERITED == 0));
            prop_assert_eq!(settled(&placed, node, OWNERS), Some(placed));
        }
    }
}

#[test]
fn a_new_folder_under_a_data_drive_looks_like_the_measured_one() {
    let root = Record::root(OWNERS);
    let folder = Record::born(&root, Node::Folder, OWNERS).expect("根は受け継がせる");
    let deeper = Record::born(&folder, Node::Folder, OWNERS).expect("子も受け継がせる");
    let list = deeper.dacl.as_deref().expect("一覧がある");
    let wanted = [(0x13, 0x001F_01FF), (0x13, 0x001F_01FF), (0x10, 0x001F_01FF), (0x1B, 0x1000_0000), (0x13, 0x0012_00A9), (0x12, 0x4), (0x12, 0x2)];
    assert_eq!(list.iter().map(|ace| (ace.flags, ace.mask)).collect::<Vec<_>>(), wanted);
}

#[test]
fn inherited_entries_given_back_are_dropped_unless_protected() {
    let root = Record::root(OWNERS);
    let file = Record::born(&root, Node::File, OWNERS).expect("根は受け継がせる");
    let given = [ace(INHERITED, 1, EVERYONE), ace(0, 2, EVERYONE)];
    let open = file.with_dacl(Some(&given), Protection::Kept, &root).expect("置ける");
    assert_eq!(open.dacl.as_ref().map(|list| list.first().map(|ace| ace.mask)), Some(Some(2)));
    let kept = file.with_dacl(Some(&given), Protection::Protected, &root).expect("置ける");
    assert_eq!(shape(kept.dacl.as_deref().expect("一覧がある")), shape(&[ace(0, 1, EVERYONE), ace(0, 2, EVERYONE)]));
}

proptest! {
    #[test]
    fn repropagating_twice_changes_nothing(given in prop::collection::vec(any_ace(), 0..6), node in node()) {
        let root = Record::root(OWNERS);
        let Some(object) = Record::born(&root, node, OWNERS) else { return Ok(()) };
        let Some(set) = object.with_dacl(Some(&given), Protection::Unprotected, &root) else { return Ok(()) };
        let once = set.repropagated(&root, &root).expect("親は一覧を持つ");
        prop_assert_eq!(once.repropagated(&root, &root), Some(once.clone()));
    }

    #[test]
    fn a_manual_child_of_the_old_parent_takes_the_new_entries(mask in 1u32..0x20_0000, next in 1u32..0x20_0000, node in node()) {
        let root = Record::root(OWNERS);
        let parent = |mask| Record { inheriting: Inheriting::Manual, protected: true, dacl: Some(vec![ace(OBJECTS | CONTAINERS, mask, EVERYONE)]), ..root.clone() };
        let child = Record::born(&parent(mask), node, OWNERS).expect("受け継がせる");
        prop_assert_eq!(child.inheriting, Inheriting::Manual);
        prop_assert!(child.dacl.iter().flatten().all(|ace| ace.flags & INHERITED == 0));
        let moved = child.repropagated(&parent(mask), &parent(next)).expect("前の親と同じ一覧");
        prop_assert_eq!(&moved, &Record { inheriting: Inheriting::Automatic, ..Record::born(&Record { inheriting: Inheriting::Automatic, ..parent(next) }, node, OWNERS).expect("受け継がせる") });
        // 前の親から受け継ぐものでない中身は測っていない。
        prop_assert_eq!(child.repropagated(&parent(mask ^ 0x20_0000), &parent(next)), None);
    }

    #[test]
    fn the_written_list_reads_back(given in prop::collection::vec(any_ace(), 0..6)) {
        let record = Record { dacl: Some(given.clone()), ..Record::root(OWNERS) };
        let acl = record.acl().expect("64 KiB に収まる");
        prop_assert_eq!(listed(&acl), Some(given));
        let descriptor = record.descriptor(Parts { owner: true, group: false, dacl: true }).expect("収まる");
        prop_assert_eq!(descriptor.group, 0);
        prop_assert!(descriptor.bytes.ends_with(&acl));
    }
}

proptest! {
    #[test]
    fn an_opener_always_asks_to_synchronize(desired in any::<u32>(), vanishes in any::<bool>(), truncates in any::<bool>(), lists in any::<bool>(), deletes in any::<bool>()) {
        let wanted = Opened { desired, vanishes, truncates }.wanted(Above { lists, deletes });
        prop_assert!(wanted & 0x10_0000 != 0);
        prop_assert!(!deletes || wanted & 0x1_0000 == 0);
        prop_assert!(!vanishes || deletes || wanted & 0x1_0000 != 0);
    }

    #[test]
    fn a_data_drive_folder_grants_reading_but_nothing_on_an_empty_list(folder in any::<bool>(), elevated in any::<bool>()) {
        let root = Record::root(OWNERS);
        let object = Record::born(&root, if folder { Node::Folder } else { Node::File }, OWNERS).expect("根は受け継がせる");
        prop_assert_eq!(object.node(), if folder { Node::Folder } else { Node::File });
        let empty = Record { dacl: Some(Vec::new()), owner: EVERYONE.to_vec(), ..object };
        prop_assert_ne!(empty.grants(crate::access::Desired(1), elevated), Some(true));
    }
}
