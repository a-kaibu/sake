use super::{Parsed, parse, text_of};
use proptest::prelude::*;

proptest! {
    #[test]
    fn a_printed_sid_reads_back(authority in 0u64..=0xFFFF_FFFF_FFFF, parts in prop::collection::vec(any::<u32>(), 1..16)) {
        let [_, _, a0, a1, a2, a3, a4, a5] = authority.to_be_bytes();
        let mut sid = vec![1, u8::try_from(parts.len()).unwrap_or(u8::MAX), a0, a1, a2, a3, a4, a5];
        sid.extend(parts.iter().flat_map(|part| part.to_le_bytes()));
        let text: Vec<u16> = text_of(&sid).encode_utf16().collect();
        prop_assert_eq!(parse(&text), Parsed::Sid(sid));
    }

    #[test]
    fn reading_never_panics_and_only_yields_whole_sids(units in prop::collection::vec(any::<u16>(), 0..40)) {
        if let Parsed::Sid(sid) = parse(&units) {
            let count = sid.get(1).copied().map(usize::from);
            prop_assert_eq!(count.map(|count| count.saturating_mul(4).saturating_add(8)), Some(sid.len()));
        }
    }
}
