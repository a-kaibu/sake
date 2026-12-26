use proptest::prelude::*;

use super::{At, Head, Length, List, Principal};

/// どれかの頭。
fn head() -> impl Strategy<Value = Head> {
    any::<[u8; 20]>().prop_map(Head::read)
}

proptest! {
    #[test]
    fn a_head_comes_back_from_its_bytes(bytes in any::<[u8; 20]>()) {
        prop_assert_eq!(Head::read(bytes).bytes(), bytes);
    }

    #[test]
    fn a_list_put_in_a_head_is_read_back(head in head(), at in any::<u32>(), acl in any::<u32>(), defaulted in any::<bool>(), system in any::<bool>()) {
        let (list, other) = if system { (List::Sacl, List::Dacl) } else { (List::Dacl, List::Sacl) };
        let with = head.with_list(list, Some(acl), defaulted);
        let target = if acl == 0 || !head.relative() { acl } else { at.wrapping_add(acl) };
        prop_assert_eq!(with.list(At(at), list), Some(target));
        prop_assert_eq!(with.list_defaulted(list), defaulted);
        prop_assert_eq!(with.list(At(at), other), head.list(At(at), other));
        prop_assert_eq!(head.with_list(list, None, defaulted).list(At(at), list), None);
    }

    #[test]
    fn a_sid_put_in_a_head_is_read_back(head in head(), at in any::<u32>(), sid in any::<u32>(), defaulted in any::<bool>(), group in any::<bool>()) {
        let (principal, other) = if group { (Principal::Group, Principal::Owner) } else { (Principal::Owner, Principal::Group) };
        let with = head.with_principal(principal, sid, defaulted);
        let target = if sid == 0 || !head.relative() { sid } else { at.wrapping_add(sid) };
        prop_assert_eq!(with.principal(At(at), principal), target);
        prop_assert_eq!(with.principal_defaulted(principal), defaulted);
        prop_assert_eq!(with.principal(At(at), other), head.principal(At(at), other));
        prop_assert_eq!(with.principal_defaulted(other), head.principal_defaulted(other));
    }

    #[test]
    fn a_length_grows_by_the_size_rounded_up_to_four(length in 0u32..0x10_0000, size in 0u32..0x10_0000) {
        prop_assert_eq!(Length(length).holding(size), Length(length.checked_add(size.next_multiple_of(4)).unwrap()));
    }
}
