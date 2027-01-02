use proptest::prelude::*;

use super::*;

fn initial() -> Names {
    Names { node: b"first".to_vec(), domain: b"(none)".to_vec() }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn names_have_at_most_sixty_four_bytes(asked: u32) {
        let expected = if asked <= 64 { Ok(usize::try_from(asked).unwrap()) } else { Err(Errno::Invalid) };
        prop_assert_eq!(length(asked), expected);
    }

    #[test]
    fn a_joined_space_shows_its_names(set in proptest::collection::vec(1_u8..=255, 0..=64)) {
        let mut hosts = Hosts::default();
        hosts.create(10, Place::INITIAL, initial());
        hosts.set(10, Field::Node, set.clone()).unwrap();
        hosts.join(11, hosts.number(10));
        prop_assert_eq!(hosts.names(11).map(|names| names.get(Field::Node)), Some(set.as_slice()));
        hosts.join(11, None);
        prop_assert_eq!(hosts.names(11), None);
    }

    #[test]
    fn a_new_space_copies_the_names(set in proptest::collection::vec(1_u8..=255, 0..=64), node: bool) {
        let field = if node { Field::Node } else { Field::Domain };
        let mut hosts = Hosts::default();
        hosts.create(10, Place::INITIAL, initial());
        prop_assert_eq!(hosts.names(10), Some(&initial()));
        hosts.set(10, field, set.clone()).unwrap();
        hosts.fork(Fork { parent: 10, child: 11 });
        hosts.create(11, Place::INITIAL, initial());
        prop_assert_eq!(hosts.names(11).map(|names| names.get(field)), Some(set.as_slice()));
        prop_assert_ne!(hosts.number(10), hosts.number(11));
        prop_assert_eq!(hosts.number(11).and_then(|number| hosts.owner_numbered(number)), Some(hosts.owner(11)));
        hosts.set(11, field, b"later".to_vec()).unwrap();
        prop_assert_eq!(hosts.names(10).map(|names| names.get(field)), Some(set.as_slice()));
    }

    #[test]
    fn a_name_is_shared_by_the_members(set in proptest::collection::vec(any::<u8>(), 0..=64), child in 11_u32..100) {
        let mut hosts = Hosts::default();
        prop_assert_eq!(hosts.set(10, Field::Node, set.clone()), Err(Errno::NotPermitted));
        hosts.create(10, Place::INITIAL, initial());
        hosts.fork(Fork { parent: 10, child });
        hosts.set(child, Field::Node, set.clone()).unwrap();
        prop_assert_eq!(hosts.names(10).map(|names| names.get(Field::Node)), Some(set.as_slice()));
        hosts.forget(child);
        prop_assert_eq!(hosts.names(child), None);
        prop_assert_eq!(hosts.members().collect::<Vec<_>>(), vec![10]);
    }

    #[test]
    fn a_renumbered_thread_keeps_its_names(former in 3_u32..100) {
        let mut hosts = Hosts::default();
        hosts.create(former, Place::INITIAL, Names { node: b"a".to_vec(), domain: b"b".to_vec() });
        let number = hosts.number(former);
        hosts.renumber(Renumbering { from: former, to: 2 });
        prop_assert_eq!(hosts.number(2), number);
        prop_assert_eq!(hosts.number(former), None);
    }
}
