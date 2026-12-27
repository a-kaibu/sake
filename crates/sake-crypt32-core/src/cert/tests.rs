use super::{Place, Property, Wanted, context, enumerated, file_time, find, property, serial_and_issuer, blob_pointer};
use crate::der::Value;
use crate::{fixture, signed};
use sake_kernel32_core::word::Word;
use proptest::prelude::*;

fn message() -> Vec<u8> {
    let file = fixture::bytes("SIGNED");
    signed::embedded(&file).unwrap().to_vec()
}

#[test]
fn the_times_of_the_epoch_and_later_are_file_times() {
    let time = |tag, body: &'static [u8]| file_time(Value { tag, all: body, body });
    assert_eq!(time(0x17, b"700101000000Z"), Some(116_444_736_000_000_000));
    assert_eq!(time(0x18, b"20000101000000Z"), Some(125_911_584_000_000_000));
    assert_eq!(time(0x17, b"700101000000"), None);
}

#[test]
fn the_signer_is_found_by_its_issuer_and_serial_only() {
    let bytes = message();
    let data = signed::signed_data(&bytes).unwrap();
    let signer = &data.signers[0];
    let serial: Vec<u8> = signer.serial.iter().rev().copied().collect();
    let found = find(&data, Wanted { issuer: signer.issuer, serial: &serial }, 0).unwrap();
    assert_eq!(find(&data, Wanted { issuer: signer.issuer, serial: &serial }, found.checked_add(1).unwrap()), None);
    assert_eq!(find(&data, Wanted { issuer: signer.issuer, serial: &serial[..1] }, 0), None);
}

proptest! {
    #[test]
    fn enumeration_runs_from_the_last_certificate(at in 0_usize..4) {
        let bytes = message();
        let data = signed::signed_data(&bytes).unwrap();
        let count = data.certificates.len();
        prop_assert_eq!(enumerated(&data, at), count.checked_sub(at).and_then(|left| left.checked_sub(1)).and_then(|index| data.certificates.get(index)));
    }

    #[test]
    fn a_context_points_inside_itself(base in 0x1000_u32..0x7000_0000, store in any::<u32>()) {
        let bytes = message();
        let data = signed::signed_data(&bytes).unwrap();
        for certificate in &data.certificates {
            let built = context(certificate, Place { word: Word::Narrow, base, store }).unwrap();
            let word = |at: usize| u32::from_le_bytes(built[at..][..4].try_into().unwrap());
            prop_assert_eq!(word(0), 1);
            prop_assert_eq!(word(16), store);
            let encoded = usize::try_from(word(4).wrapping_sub(base)).unwrap();
            prop_assert_eq!(&built[encoded..][..certificate.encoded.len()], certificate.encoded);
            prop_assert_eq!(word(12), base.wrapping_add(24));
        }
    }

    /// CRYPT_DATA_BLOB の番地の欄は大きさの後の番地の境にあり、64 ビットだけ上半分がある。
    #[test]
    fn the_pointer_of_a_blob_follows_its_size(blob in 0_u32..0x7000_0000) {
        prop_assert_eq!(blob_pointer(Word::Narrow, blob), (blob.wrapping_add(4), None));
        prop_assert_eq!(blob_pointer(Word::Wide, blob), (blob.wrapping_add(8), Some(blob.wrapping_add(12))));
        prop_assert_eq!(serial_and_issuer(Word::Narrow, blob), [blob.wrapping_add(4), blob.wrapping_add(24)]);
        prop_assert_eq!(serial_and_issuer(Word::Wide, blob), [blob.wrapping_add(8), blob.wrapping_add(48)]);
    }

    /// x64 の CERT_CONTEXT は番地が 8 バイトで、CERT_INFO を 40 バイト目に置く。通し番号と発行者は CERT_INFO の 8 と 48 バイト目にある。
    #[test]
    fn a_wide_context_points_inside_itself(base in 0x1000_u32..0x7000_0000, store in any::<u32>()) {
        let bytes = message();
        let data = signed::signed_data(&bytes).unwrap();
        for certificate in &data.certificates {
            let built = context(certificate, Place { word: Word::Wide, base, store }).unwrap();
            let dword = |at: usize| u32::from_le_bytes(built[at..][..4].try_into().unwrap());
            let pointer = |at: usize| u64::from_le_bytes(built[at..][..8].try_into().unwrap());
            prop_assert_eq!(dword(0), 1);
            prop_assert_eq!(pointer(32), u64::from(store));
            let encoded = usize::try_from(pointer(8).wrapping_sub(u64::from(base))).unwrap();
            prop_assert_eq!(&built[encoded..][..certificate.encoded.len()], certificate.encoded);
            prop_assert_eq!(pointer(24), u64::from(base.wrapping_add(40)));
            let [serial, issuer] = serial_and_issuer(Word::Wide, 40);
            let at = usize::try_from(issuer).unwrap();
            let name = usize::try_from(pointer(at.wrapping_add(8)).wrapping_sub(u64::from(base))).unwrap();
            prop_assert_eq!(&built[name..][..usize::try_from(dword(at)).unwrap()], certificate.issuer);
            prop_assert_eq!(usize::try_from(dword(usize::try_from(serial).unwrap())).unwrap(), certificate.serial.len());
        }
    }

    #[test]
    fn hashes_have_their_lengths(bytes in proptest::collection::vec(any::<u8>(), 0..80), id in any::<u32>()) {
        match property(&bytes, id) {
            Property::Value(value) => prop_assert!(matches!(value.len(), 16 | 20 | 32) || id == 20),
            Property::Missing | Property::Unread => prop_assert!(!matches!(id, 3 | 4 | 107)),
        }
    }

    #[test]
    fn times_never_panic(tag in any::<u8>(), body in "[0-9Z]{0,20}") {
        let answer = file_time(Value { tag, all: body.as_bytes(), body: body.as_bytes() });
        prop_assert!(answer.is_none_or(|time| time > 0));
    }
}
