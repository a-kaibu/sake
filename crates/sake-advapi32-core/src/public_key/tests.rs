//! 公開鍵の並び。

use proptest::prelude::*;

use sake_cng_core::Hash;

use super::{Export, RsaPublic, Signed, export_request, import_flags, wide_refused_header, wide_short_header};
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

/// 旗: 名のある値か、どの値でも。
fn flags() -> impl Strategy<Value = u32> {
    prop_oneof![4 => prop::sample::select(vec![0u32, 1, 2, 0x1234]), 1 => any::<u32>()]
}

proptest! {
    /// x64 の残すバイトは、鍵の状態で断る種類の頭と、8 バイト以上の短い受け取り先の並びの頭だけ。
    #[test]
    fn wide_leftovers_follow_the_request(kind in prop_oneof![Just(6u32), Just(7), Just(99), any::<u32>()], flags in prop_oneof![Just(0u32), any::<u32>()], blob in proptest::collection::vec(any::<u8>(), 8..40), room in 0u32..40) {
        let request = Export { kind, flags };
        let refused = wide_refused_header(request);
        prop_assert_eq!(refused.is_some(), export_request(request) == Err(Refused::KeyState));
        if let Some(header) = refused {
            prop_assert_eq!(u32::from(header[0]), kind);
        }
        let short = wide_short_header(&blob, room);
        prop_assert_eq!(short.is_some(), room >= 8);
        if let Some(header) = short {
            prop_assert_eq!(&header[..], &blob[..8]);
        }
    }

    /// 取り込みの旗は 0 と CRYPT_EXPORTABLE、書き出しは旗 0 の公開鍵だけが通る。旗の誤りは鍵の種類より先に断る。
    #[test]
    fn requests_pass_only_what_was_measured(flags in flags(), kind in prop_oneof![4 => prop::sample::select(vec![6u32, 7, 99]), 1 => any::<u32>()]) {
        let import = import_flags(flags);
        prop_assert_eq!(import.is_ok(), flags <= 1);
        prop_assert_eq!(import == Err(Refused::Flags), flags == 0x1234);
        let export = export_request(Export { kind, flags });
        prop_assert_eq!(export.is_ok(), flags == 0 && kind == 6);
        prop_assert_eq!(export == Err(Refused::Flags), flags == 0x1234);
        prop_assert_eq!(export == Err(Refused::KeyState), flags == 0 && [7, 99].contains(&kind));
    }

    /// 値は取り込んだ並びの欄そのもの。
    #[test]
    fn parameters_are_the_fields_of_the_blob(exchange in any::<bool>(), length in 48u32..=80, which in prop_oneof![4 => 0u32..12, 1 => any::<u32>()]) {
        let algorithm: u32 = if exchange { 0xA400 } else { 0x2400 };
        let bits = length << 3;
        let mut blob = vec![6, 2, 0, 0];
        blob.extend([algorithm, 0x3141_5352, bits, 65537].iter().flat_map(|word| word.to_le_bytes()));
        blob.resize(100, 0xA5);
        let key = RsaPublic::import(&blob).map_err(|refused| TestCaseError::fail(format!("{refused:?}")))?;
        let number = |value: u32| Param::Value(value.to_le_bytes().to_vec());
        let wanted = match which {
            2 => Param::NotFound,
            6 => number(0x3B),
            7 => number(algorithm),
            8 | 9 => number(bits),
            _ => Param::Unmeasured,
        };
        prop_assert_eq!(key.param(which), wanted);
    }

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
