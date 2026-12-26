use super::{Display, Piece, Written, display, entries, text};
use crate::{fixture, signed};
use proptest::prelude::*;

/// 署名者の証明書の持ち主の名前。
fn subject() -> Vec<u8> {
    let file = fixture::bytes("SIGNED");
    let data = signed::signed_data(signed::embedded(&file).unwrap()).unwrap();
    let serial = data.signers[0].serial;
    data.certificates.iter().find(|c| c.serial == serial).unwrap().subject.to_vec()
}

#[test]
fn the_subject_reads_as_windows_writes_it() {
    let name = subject();
    assert_eq!(text(&name, 3).unwrap().full(), "C=JP, S=Tokyo, L=Chiyoda, O=sake test, OU=guests, CN=sake test signer");
    assert_eq!(display(&name, &Display::Simple).unwrap().full(), "sake test signer");
    assert_eq!(display(&name, &Display::Attribute("2.5.4.12")).unwrap().full(), "");
}

proptest! {
    #[test]
    fn fitted_text_ends_with_nul_and_fits(key in ".{0,8}", value in ".{0,20}", room in 0_u32..40) {
        let written = Written(vec![Piece::Numbered(key), Piece::Text(value)]);
        let units = written.fitted(room);
        prop_assert!(units.len() <= usize::try_from(room).unwrap());
        prop_assert_eq!(units.last().copied(), (room > 0).then_some(0));
        if room >= written.needed() {
            prop_assert_eq!(units.len(), usize::try_from(written.needed()).unwrap());
            let all: Vec<u16> = written.full().encode_utf16().chain([0]).collect();
            prop_assert_eq!(units, all);
        }
    }

    #[test]
    fn a_missing_attribute_displays_as_empty(oid in "[0-9.]{1,12}") {
        let name = subject();
        let shown = display(&name, &Display::Attribute(&oid)).unwrap().full();
        let held = entries(&name).unwrap().into_iter().find(|entry| entry.oid == oid).map(|entry| entry.value);
        prop_assert_eq!(shown, held.unwrap_or_default());
    }

    #[test]
    fn any_bytes_give_names_or_nothing(bytes in proptest::collection::vec(any::<u8>(), 0..60), kind in any::<u32>()) {
        let listed = entries(&bytes);
        let written = text(&bytes, kind);
        prop_assert!(listed.is_some() || written.is_none());
    }

    #[test]
    fn the_reverse_flag_reverses_the_parts(flags in prop_oneof![Just(0_u32), Just(0x4000_0000), Just(0x0800_0000)]) {
        let name = subject();
        let forward = text(&name, 3 | flags).unwrap().full();
        let backward = text(&name, 3 | flags | 0x0200_0000).unwrap().full();
        prop_assert_eq!(forward.len(), backward.len());
        prop_assert!(forward.starts_with("C=JP") && backward.ends_with("C=JP"));
    }
}
