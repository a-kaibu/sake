//! 通知の配り先の性質の試験。

use proptest::prelude::*;

use super::{Center, Posting, Registration, observable};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

proptest! {
    #[test]
    fn delivery_matches_the_model(added in prop::collection::vec((0_u64..3, 0_u64..3, 0_u64..3), 0..10), removed in 0_u64..4, name in 0_u64..3, object in 0_u64..3) {
        let mut center = Center::default();
        let mut model = Vec::new();
        for (selector, (observer, kind, filter)) in (0_u64..).zip(&added) {
            center.add(Registration { observer: *observer, selector, name: vec![u16::try_from(*kind).unwrap()], object: *filter });
            model.push((*observer, selector, *kind, *filter));
        }
        center.remove(removed);
        model.retain(|entry| entry.0 != removed);
        let expected: Vec<(u64, u64)> = model.iter().filter(|entry| entry.2 == name && (entry.3 == 0 || entry.3 == object)).map(|entry| (entry.0, entry.1)).collect();
        prop_assert_eq!(center.receivers(Posting { name: &[u16::try_from(name).unwrap()], object }), expected);
    }

    #[test]
    fn only_names_that_never_post_or_the_app_posts_are_observable(rest in "[A-Za-z]{0,30}") {
        prop_assert!(observable(&units("NSWindowDidMoveNotification")));
        prop_assert!(!observable(&units("NSWindowWillCloseNotification")));
        let system = format!("NSApp{rest}");
        prop_assert!(!observable(&units(&system)));
        let own = format!("x{rest}");
        prop_assert!(observable(&units(&own)));
    }
}
