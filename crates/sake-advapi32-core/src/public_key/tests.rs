//! 公開鍵の並び。

use proptest::prelude::*;

use sake_cng_core::Hash;

use super::{Export, RsaPublic, Signed, export_request, import_flags};
use crate::key::{Param, Refused};

/// 512 ビットの鍵の並び。
fn blob() -> Vec<u8> {
    let mut blob = vec![6, 2, 0, 0];
    for word in [0x2400_u32, 0x3141_5352, 512, 65537] {
        blob.extend_from_slice(&word.to_le_bytes());
    }
    blob.extend([0xA5; 64]);
    blob
}

/// `at` バイト目を `value` にした並びの断り。
fn refused(at: usize, value: u8) -> Option<Refused> {
    let mut changed = blob();
    *changed.get_mut(at)? = value;
    RsaPublic::import(&changed).err()
}

#[test]
fn refusals_follow_the_blob() {
    assert_eq!(refused(0, 99), Some(Refused::Type));
    assert_eq!(refused(1, 3), Some(Refused::Version));
    assert_eq!(refused(2, 1), None);
    assert_eq!(refused(4, 1), Some(Refused::Data));
    assert_eq!(refused(13, 0), Some(Refused::Length));
    assert_eq!(refused(13, 8), Some(Refused::Length));
    assert_eq!(RsaPublic::import(&blob()).map(|key| (key.blob(), key.param(9))), Ok((blob(), Param::Value(vec![0, 2, 0, 0]))));
    assert_eq!(import_flags(1), Ok(()));
    assert_eq!(import_flags(0x1234), Err(Refused::Flags));
    assert_eq!(export_request(Export { kind: 6, flags: 0 }), Ok(()));
    assert_eq!(export_request(Export { kind: 7, flags: 0 }), Err(Refused::KeyState));
}

#[test]
fn a_signature_not_below_the_modulus_is_out_of_range() -> Result<(), Refused> {
    let key = RsaPublic::import(&blob())?;
    let verify = |signature: &[u8]| key.verify(Signed { named: Hash::Sha1, digest: &[1; 20], signature, flags: 0 });
    assert_eq!(verify(&[0xA5; 64]), Err(Refused::Range));
    assert_eq!(verify(&[0xFF; 64]), Err(Refused::Range));
    assert_eq!(verify(&[0x11; 64]), Ok(false));
    assert_eq!(verify(&[0xFF; 63]), Ok(false));
    Ok(())
}

proptest! {
    #[test]
    fn any_blob_is_answered(blob in proptest::collection::vec(any::<u8>(), 0..200)) {
        if let Ok(key) = RsaPublic::import(&blob) {
            let mut kept = blob.clone();
            kept.truncate(key.blob().len());
            if let Some(reserved) = kept.get_mut(2..4) {
                reserved.fill(0);
            }
            prop_assert_eq!(key.blob(), kept);
        }
    }
}
