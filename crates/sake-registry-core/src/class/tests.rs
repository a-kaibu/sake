use proptest::prelude::*;

use super::*;

fn forms() -> impl Strategy<Value = Encoding> {
    prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)]
}

/// `written` が入れ物に書く単位の数 (終わりの 0 を含む)。
fn units_written(written: Written, class: u32) -> u32 {
    match written {
        Written::Nothing => 0,
        Written::Whole => class.saturating_add(1),
        Written::Cut(kept) => kept.saturating_add(1),
    }
}

proptest! {
    #[test]
    fn a_query_writes_only_what_fits(chars in forms(), class in 0_u32..600, room in 0_u32..600) {
        let answer = queried(chars, class, room);
        prop_assert!(units_written(answer.written, class) <= room);
        prop_assert_eq!(answer.status.is_ok(), answer.written == Written::Whole || room == 0);
    }

    #[test]
    fn a_listing_writes_only_what_fits(chars in forms(), class in 0_u32..600, room in 0_u32..600) {
        let answer = listed(chars, class, room);
        prop_assert!(units_written(answer.written, class) <= room);
        prop_assert_eq!(answer.status.is_ok(), answer.written == Written::Whole);
        prop_assert!(answer.status.is_err() || answer.named);
    }

    #[test]
    fn a_class_is_no_longer_than_the_longest(extra in 0_usize..3, short in 0_usize..3) {
        prop_assert!(Class::new(vec![1; LONGEST.saturating_sub(short)]).is_some());
        prop_assert!(Class::new(vec![1; LONGEST.saturating_add(1).saturating_add(extra)]).is_none());
    }
}
