use proptest::prelude::*;

use crate::tests::files;
use crate::Refusal;

proptest! {
    #[test]
    fn a_lent_description_is_placed_in_another_table(closed in any::<bool>(), at in prop_oneof![Just(None), (0i32..20).prop_map(Some), Just(Some(-1))]) {
        let mut files = files();
        let original = files.listener_open(5).unwrap();
        let lent = files.borrow_out(original).unwrap();
        if closed {
            files.close(original).unwrap();
        }
        // (持っている間は、閉じても開いたものは残る)
        prop_assert!(files.listener_alive(5));
        match files.place(lent, at, true) {
            Ok(fd) => {
                prop_assert!(at.is_none_or(|wanted| wanted == fd));
                prop_assert_eq!(files.listener_of(fd), Ok(5));
                files.close(fd).unwrap();
            }
            Err(refused) => prop_assert_eq!((refused, at.is_some_and(|wanted| u32::try_from(wanted).is_ok_and(|wanted| wanted < files.descriptor_limit()))), (Refusal::BadDescriptor.into(), false)),
        }
        let lent = files.borrow_out(original);
        if let Ok(lent) = lent {
            files.close(original).unwrap();
            files.give_back(lent).unwrap();
        }
        prop_assert!(!files.listener_alive(5));
    }
}
