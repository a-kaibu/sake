use super::{certificate, embedded, signed_data};
use crate::fixture;
use proptest::prelude::*;


#[test]
fn the_signed_file_holds_one_signer_and_two_certificates() {
    let signed = fixture::bytes("SIGNED");
    let data = signed_data(embedded(&signed).unwrap()).unwrap();
    assert_eq!(data.content_type, "1.3.6.1.4.1.311.2.1.4");
    assert_eq!(data.certificates.len(), 2);
    let [signer] = data.signers.as_slice() else { panic!("one signer") };
    assert_eq!(signer.serial, [1, 0xa2, 0xb3, 0xc4, 0xd5, 0xe6, 0xf7, 8]);
    assert_eq!(signer.hash.oid, "2.16.840.1.101.3.4.2.1");
    let leaf = data.certificates.iter().find(|c| c.serial == signer.serial).unwrap();
    assert_eq!(leaf.issuer, signer.issuer);
    assert_eq!(certificate(leaf.encoded).as_ref(), Some(leaf));
}

#[test]
fn a_file_without_a_signature_has_none() {
    assert_eq!(embedded(&fixture::bytes("PLAIN")), None);
    assert_eq!(embedded(b"not an image"), None);
}

proptest! {
    #[test]
    fn a_changed_or_cut_file_never_panics(at in any::<prop::sample::Index>(), byte in any::<u8>(), cut in any::<prop::sample::Index>()) {
        let mut changed = fixture::bytes("SIGNED");
        let at = at.index(changed.len());
        changed[at] = byte;
        let kept = &changed[..=cut.index(changed.len())];
        for file in [changed.as_slice(), kept] {
            if let Some(message) = embedded(file) {
                let parsed = signed_data(message);
                prop_assert!(parsed.is_none_or(|data| data.certificates.iter().all(|c| certificate(c.encoded).is_some())));
            }
        }
    }

    #[test]
    fn any_bytes_are_refused_or_parsed(bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
        prop_assert!(embedded(&bytes).is_none());
        let parsed = signed_data(&bytes);
        prop_assert!(parsed.is_none_or(|data| data.signers.len() <= bytes.len()));
        let cert = certificate(&bytes);
        prop_assert!(cert.is_none_or(|c| c.encoded == bytes.as_slice()));
    }
}
