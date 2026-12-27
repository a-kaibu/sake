use super::{Refused, Request, param};
use crate::{fixture, signed};
use sake_kernel32_core::word::Word;
use proptest::prelude::*;

fn message() -> Vec<u8> {
    let file = fixture::bytes("SIGNED");
    signed::embedded(&file).unwrap().to_vec()
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..][..4].try_into().unwrap())
}

proptest! {
    #[test]
    fn the_signer_has_the_measured_size_wherever_it_is_written(base in any::<u32>()) {
        let bytes = param(&message(), Request { kind: 6, index: 0, base, word: Word::Narrow }).unwrap();
        prop_assert_eq!(bytes.len(), 0x328);
        // 発行者の番地は入れ物の中を指す。
        let issuer = word(&bytes, 8).wrapping_sub(base);
        prop_assert!(usize::try_from(issuer).unwrap() < bytes.len());
    }

    #[test]
    fn the_wide_signer_points_at_its_issuer(base in 0_u32..0x7000_0000) {
        let bytes = param(&message(), Request { kind: 6, index: 0, base, word: Word::Wide }).unwrap();
        // 発行者の CRYPT_DATA_BLOB は 8 バイト目から (大きさ 4、詰め物 4、番地 8)。
        let issuer = u64::from_le_bytes(bytes[16..][..8].try_into().unwrap()).wrapping_sub(u64::from(base));
        prop_assert!(usize::try_from(issuer).unwrap() < bytes.len());
    }

    #[test]
    fn any_kind_and_index_answers_or_refuses(kind in any::<u32>(), index in any::<u32>()) {
        let answer = param(&message(), Request { kind, index, base: 0x1000, word: Word::Narrow });
        if kind > 0x100 {
            prop_assert_eq!(answer, Err(Refused::Kind));
        } else if kind == 6 && index > 0 {
            prop_assert_eq!(answer, Err(Refused::Index));
        }
    }

    #[test]
    fn bytes_that_are_not_a_message_are_unread(bytes in proptest::collection::vec(any::<u8>(), 0..100)) {
        prop_assert_eq!(param(&bytes, Request { kind: 6, index: 0, base: 0, word: Word::Narrow }), Err(Refused::Unread));
    }
}
