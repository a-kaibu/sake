use proptest::prelude::*;

use super::*;

fn names() -> impl Strategy<Value = Vec<String>> {
    prop::collection::vec("(Users|BUILTIN|Everyone|NT AUTHORITY\\\\SYSTEM|Guest|SAKE|sake|no-such-name|NT AUTHORITY|)", 0..8)
}

proptest! {
    #[test]
    fn the_status_counts_what_was_found(found in 0_u32..5, more in 0_u32..5) {
        let status = mapped(Tally { found, total: found.wrapping_add(more) });
        prop_assert_eq!(status == 0, more == 0);
        prop_assert_eq!(status == NONE_MAPPED, more != 0 && found == 0);
    }

    #[test]
    fn the_relative_number_is_the_last_part(parts in prop::collection::vec(any::<u32>(), 0..5), kind in 1_u32..11) {
        let sid: Vec<u8> = [1, 0, 0, 0, 0, 0, 0, 5].into_iter().chain(parts.iter().flat_map(|part| part.to_le_bytes())).collect();
        let one = Translated { kind, domain: 0, sid: Some(sid) };
        let expected = if kind == Kind::Domain.code() { NONE } else { parts.last().copied().unwrap_or(0) };
        prop_assert_eq!(one.relative(), expected);
    }

    #[test]
    fn every_name_points_into_the_domain_list(names in names()) {
        let (domains, translated) = translate(&names).unwrap();
        prop_assert_eq!(translated.len(), names.len());
        for one in translated {
            if one.sid.is_some() {
                prop_assert!(usize::try_from(one.domain).unwrap() < domains.len());
            } else {
                prop_assert_eq!((one.kind, one.domain), (UNKNOWN_USE, NONE));
            }
        }
    }
}
