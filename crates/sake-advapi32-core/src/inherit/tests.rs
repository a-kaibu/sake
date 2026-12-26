//! 継承の性質の試験と、Windows で測った並び (guest/namedsec.golden の created)。

use proptest::prelude::*;

use super::{Ace, CONTAINERS, INHERIT_ONLY, INHERITED, NO_PROPAGATE, Node, OBJECTS, Owners, inherited, settled};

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
