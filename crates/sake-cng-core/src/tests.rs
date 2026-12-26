//! 公開鍵の性質。Windows 実機との照合は guest/bcryptkey.c の縦断試験。

use p256::ecdsa::signature::hazmat::PrehashSigner;
use proptest::prelude::*;

use crate::{Algorithm, BlobType, Curve, INVALID_SIGNATURE, Keys, Named, Padding, PublicKey, SUCCESS, algorithm_named};

const P256: Algorithm = Algorithm::Ecdsa { curve: Curve::P256 };

#[test]
fn names_are_exact() {
    let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
    assert_eq!(algorithm_named(&units("RSA")), Some(Named::Known(Algorithm::Rsa)));
    assert_eq!(algorithm_named(&units("ecdsa_p256")), Some(Named::OtherCase));
    assert_eq!(algorithm_named(&units("RS")), None);
    assert_eq!(algorithm_named(&units("RNG")), None);
}

#[test]
fn handles_are_not_reused() {
    let Some((blob, _)) = signed([7; 32], &[1; 32]) else { panic!("鍵を作れる") };
    let key = PublicKey::import(P256, BlobType::EccPublic, &blob).expect("公開鍵").expect("曲線の上");
    let mut keys = Keys::default();
    let first = keys.add(key.clone()).expect("渡せる");
    assert!(keys.destroy(first));
    assert!(!keys.destroy(first));
    assert_ne!(keys.add(key), Some(first));
    assert_eq!(keys.key(first), None);
}

/// 秘密の数 `secret` の鍵の並びと、`hash` の署名。
fn signed(secret: [u8; 32], hash: &[u8; 32]) -> Option<(Vec<u8>, Vec<u8>)> {
    let key = p256::ecdsa::SigningKey::from_slice(&secret).ok()?;
    let point = key.verifying_key().to_encoded_point(false);
    let mut blob = [0x3153_4345_u32.to_le_bytes(), 32_u32.to_le_bytes()].concat();
    blob.extend_from_slice(point.as_bytes().get(1..)?);
    let signature: p256::ecdsa::Signature = key.sign_prehash(hash).ok()?;
    Some((blob, signature.to_bytes().to_vec()))
}

fn kind() -> impl Strategy<Value = BlobType> {
    prop_oneof![Just(BlobType::RsaPublic), Just(BlobType::EccPublic), Just(BlobType::Public), Just(BlobType::RsaPrivate), Just(BlobType::Other)]
}

fn algorithm() -> impl Strategy<Value = Algorithm> {
    prop_oneof![Just(Algorithm::Rsa), Just(P256), Just(Algorithm::Ecdsa { curve: Curve::P384 }), Just(Algorithm::Ecdsa { curve: Curve::P521 })]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 署名は確かめられ、署名かハッシュの一つのビットを変えると合わない。書き出した並びは同じ鍵を読む。
    #[test]
    fn a_changed_signature_does_not_verify(secret in any::<[u8; 32]>(), hash in any::<[u8; 32]>(), at in any::<prop::sample::Index>(), bit in 0..8_u32) {
        let Some((blob, signature)) = signed(secret, &hash) else { return Ok(()) };
        let key = PublicKey::import(P256, BlobType::EccPublic, &blob).expect("公開鍵").expect("曲線の上");
        prop_assert_eq!(key.verify(Padding::None, 0, &hash, &signature), Some(SUCCESS));
        let mut changed = signature.clone();
        changed[at.index(signature.len())] ^= 1 << bit;
        prop_assert_eq!(key.verify(Padding::None, 0, &hash, &changed), Some(INVALID_SIGNATURE));
        let mut other = hash;
        other[at.index(other.len())] ^= 1 << bit;
        prop_assert_eq!(key.verify(Padding::None, 0, &other, &signature), Some(INVALID_SIGNATURE));
        let exported = key.export(BlobType::Public).expect("公開の種類").expect("書き出せる");
        prop_assert_eq!(PublicKey::import(P256, BlobType::Public, exported), Some(Ok(key.clone())));
    }

    /// どんなバイト列を読ませても答え、読めた鍵は書き出して読み直せる。
    #[test]
    fn any_blob_is_answered(algorithm in algorithm(), kind in kind(), blob in proptest::collection::vec(any::<u8>(), 0..200)) {
        if let Some(Ok(key)) = PublicKey::import(algorithm, kind, &blob) {
            let exported = key.export(BlobType::Public).expect("公開の種類").expect("書き出せる");
            prop_assert_eq!(PublicKey::import(algorithm, BlobType::Public, exported), Some(Ok(key.clone())));
        }
    }
}
