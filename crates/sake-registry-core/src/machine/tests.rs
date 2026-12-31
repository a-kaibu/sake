use proptest::prelude::*;

use super::*;
use crate::names::{Spelling, walk};
use crate::testing::PROCESSOR;

proptest! {
    /// 予め決まったキーは初めの一度だけ作り、後から作ったキーは残る。二つの見え方の SYSTEM は一つのキー。
    #[test]
    fn the_roots_are_planted_once(order in prop::collection::vec(prop_oneof![Just(Root::User), Just(Root::Machine), Just(Root::Machine64)], 1..6)) {
        let mut registry = Registry::default();
        prop_assert!(registry.is_bare());
        let first = registry.root(Root::User, PROCESSOR);
        prop_assert!(!registry.is_bare());
        let made = registry.add(first, &units("Made"), Known::All);
        for root in order {
            let id = registry.root(root, PROCESSOR);
            prop_assert_eq!(registry.node(id).unwrap().parent, None);
            prop_assert_eq!(registry.child(first, &units("MADE")), Some(made));
        }
        let manager = SESSION_MANAGER.join("\\");
        let [narrow, wide] = [Root::Machine, Root::Machine64].map(|root| {
            let root = registry.root(root, PROCESSOR);
            walk(&registry, root, &units(&manager), Spelling::Open)
        });
        prop_assert!(matches!(narrow, Ok(Some(_))));
        prop_assert_eq!(narrow, wide);
    }
}
