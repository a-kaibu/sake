use proptest::prelude::*;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::word::Word;

use super::calls::Described;
use super::{At, Head, Length, List, Principal};

/// 幅が x64 か `wide` のプログラムの、記述子の関数の借りるもの。
pub(super) fn described(heap: &mut SoleHeap, wide: bool) -> Described<'_> {
    Described { guest: heap.guest(), word: if wide { Word::Wide } else { Word::Narrow } }
}

/// どれかの頭。
fn head() -> impl Strategy<Value = Head> {
    any::<[u8; 20]>().prop_map(Head::read)
}

proptest! {
    /// x64 の形は、頭を往復し、4 GiB より先を指す番地を拒む。
    #[test]
    fn a_wide_head_comes_back_from_its_bytes(head in head(), high in 1u64..=u64::from(u32::MAX)) {
        prop_assert_eq!(Head::read_wide(head.bytes_wide()), Some(head));
        let mut bytes = head.bytes_wide();
        bytes[8..16].copy_from_slice(&(high << 32).to_le_bytes());
        prop_assert_eq!(Head::read_wide(bytes), None);
    }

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
