//! 公開鍵の性質。Windows 実機との照合は guest/bcryptkey.c の縦断試験。

use p256::ecdsa::signature::hazmat::PrehashSigner;
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use crate::{Algorithm, BlobType, Curve, Hash, Held, INVALID_HANDLE, INVALID_PARAMETER, INVALID_SIGNATURE, Key, Keys, Named, Padding, Request, SUCCESS, Unfinished, algorithm_named, stored_algorithm_named, blob_type};

const P256: Algorithm = Algorithm::Ecdsa { curve: Curve::P256 };

#[test]
fn names_are_exact() {
    let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
    assert_eq!(algorithm_named(&units("RSA")), Some(Named::Known(Algorithm::Rsa)));
    assert_eq!(algorithm_named(&units("ecdsa_p256")), Some(Named::OtherCase));
    assert_eq!(algorithm_named(&units("RS")), None);
    assert_eq!(algorithm_named(&units("RNG")), None);
    assert_eq!(algorithm_named(&units("ECDH_P256")), None);
    assert_eq!(stored_algorithm_named(&units("ECDH_P256")), Some(Named::Known(Algorithm::Ecdh { curve: Curve::P256 })));
    assert_eq!(stored_algorithm_named(&units("ecdh_p256")), Some(Named::OtherCase));
    assert_eq!(stored_algorithm_named(&units("RSA")), Some(Named::Known(Algorithm::Rsa)));
}

#[test]
fn handles_are_not_reused() {
    let Some((blob, _)) = signed([7; 32], &[1; 32]) else { panic!("鍵を作れる") };
    let key = Key::import(P256, BlobType::EccPublic, &blob).expect("公開鍵").expect("曲線の上");
    let mut keys = Keys::default();
    let first = keys.add(Held::Ready(key.clone())).expect("渡せる");
    assert!(keys.destroy(first));
    assert!(!keys.destroy(first));
    assert_ne!(keys.add(Held::Ready(key)), Some(first));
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
    prop_oneof![
        Just(BlobType::RsaPublic),
        Just(BlobType::EccPublic),
        Just(BlobType::Public),
        Just(BlobType::RsaPrivate),
        Just(BlobType::RsaFull),
        Just(BlobType::EccPrivate),
        Just(BlobType::Private),
        Just(BlobType::Other)
    ]
}

fn algorithm() -> impl Strategy<Value = Algorithm> {
    prop_oneof![Just(Algorithm::Rsa), Just(P256), Just(Algorithm::Ecdsa { curve: Curve::P384 }), Just(Algorithm::Ecdsa { curve: Curve::P521 })]
}

/// 作った鍵の書き出した秘密の並びは同じ鍵を読み、その署名は公開の部分で確かめられる。
fn signs_and_verifies(algorithm: Algorithm, bits: u32, padding: Padding, flags: u32, seed: [u8; 32], hash: &[u8; 32]) -> Result<(), TestCaseError> {
    let started = Unfinished::begin(algorithm, Request { bits, flags: 0 }).expect("測ったビット数").expect("始められる");
    let key = started.finish(seed).expect("作れる");
    let secret = key.export(BlobType::Private, Some(8192)).expect("秘密の並び").bytes.expect("書き出せる");
    prop_assert_eq!(Key::import(algorithm, BlobType::Private, &secret), Some(Ok(key.clone())));
    let signature = key.sign(padding, key.public().pad_flags(flags), hash, Some(8192), seed).expect("署名").bytes.expect("署名のバイト列");
    prop_assert_eq!(key.public().verify(padding, key.public().pad_flags(flags), hash, &signature), Some(SUCCESS));
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    #[test]
    fn a_made_key_signs_what_it_verifies(seed in any::<[u8; 32]>(), hash in any::<[u8; 32]>()) {
        signs_and_verifies(P256, 256, Padding::None, 0, seed, &hash)?;
        signs_and_verifies(Algorithm::Rsa, 768, Padding::Pkcs1(Some(Hash::Sha256)), 2, seed, &hash)?;
        signs_and_verifies(Algorithm::Rsa, 768, Padding::Pss { hash: Hash::Sha256, salt: 20 }, 8, seed, &hash)?;
        signs_and_verifies(Algorithm::Rsa, 768, Padding::Pss { hash: Hash::Sha256, salt: 0 }, 0, seed, &hash)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 署名は確かめられ、署名かハッシュの一つのビットを変えると合わない。書き出した並びは同じ鍵を読む。
    #[test]
    fn a_changed_signature_does_not_verify(secret in any::<[u8; 32]>(), hash in any::<[u8; 32]>(), at in any::<prop::sample::Index>(), bit in 0..8_u32) {
        let Some((blob, signature)) = signed(secret, &hash) else { return Ok(()) };
        let key = Key::import(P256, BlobType::EccPublic, &blob).expect("公開鍵").expect("曲線の上");
        prop_assert_eq!(key.public().verify(Padding::None, key.public().pad_flags(0), &hash, &signature), Some(SUCCESS));
        let mut changed = signature.clone();
        changed[at.index(signature.len())] ^= 1 << bit;
        prop_assert_eq!(key.public().verify(Padding::None, key.public().pad_flags(0), &hash, &changed), Some(INVALID_SIGNATURE));
        let mut other = hash;
        other[at.index(other.len())] ^= 1 << bit;
        prop_assert_eq!(key.public().verify(Padding::None, key.public().pad_flags(0), &other, &signature), Some(INVALID_SIGNATURE));
        let exported = key.export(BlobType::Public, Some(8192)).expect("公開の種類").bytes.expect("書き出せる");
        prop_assert_eq!(Key::import(P256, BlobType::Public, &exported), Some(Ok(key.clone())));
    }

    /// どんなバイト列を読ませても答え、読めた鍵は書き出して読み直せる。
    #[test]
    fn any_blob_is_answered(algorithm in algorithm(), kind in kind(), blob in proptest::collection::vec(any::<u8>(), 0..200)) {
        if let Some(Ok(key)) = Key::import(algorithm, kind, &blob) {
            let exported = key.export(BlobType::Public, Some(8192)).expect("公開の種類").bytes.expect("書き出せる");
            let again = Key::import(algorithm, BlobType::Public, &exported).expect("公開の並び").expect("読める");
            prop_assert_eq!(again.public(), key.public());
        }
    }
}

proptest! {
    /// 仕上げていない RSA の鍵は長さを差し替えられ、楕円曲線の鍵の長さは曲線のビット数。
    #[test]
    fn accepted_lengths_replace_the_bits_of_a_pending_key(steps in 8u32..256) {
        let bits = steps.saturating_mul(64);
        let rsa = Unfinished::begin(Algorithm::Rsa, Request { bits: 1024, flags: 0 }).unwrap().unwrap();
        prop_assert_eq!(rsa.with_bits(bits).length(), bits);
        let curve = Unfinished::begin(Algorithm::Ecdsa { curve: Curve::P384 }, Request { bits: 0, flags: 0 }).unwrap().unwrap();
        prop_assert_eq!(curve.length(), 384);
    }
}

/// 名前の単位の列。
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 表の置き換えの一手。
#[derive(Debug, Clone)]
enum Step {
    Add(Held),
    Put(usize, Held),
    Destroy(usize),
}

/// 使える鍵 (秘密の部分の有無) か、仕上げていない鍵。
fn held() -> impl Strategy<Value = Held> {
    let Some((blob, _)) = signed([7; 32], &[1; 32]) else { panic!("鍵を作れる") };
    let Some(Ok(key)) = Key::import(P256, BlobType::EccPublic, &blob) else { panic!("曲線の上") };
    let public = key.public().clone();
    let pending = (8u32..64).prop_map(|steps| Held::Unfinished(Unfinished::begin(Algorithm::Rsa, Request { bits: steps.saturating_mul(64), flags: 0 }).unwrap().unwrap()));
    let ready = proptest::option::of(proptest::collection::vec(any::<u8>(), 1..8)).prop_map(move |secret| Held::Ready(Key { public: public.clone(), secret }));
    prop_oneof![pending, ready]
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![held().prop_map(Step::Add), (0usize..6, held()).prop_map(|(at, held)| Step::Put(at, held)), (0usize..6).prop_map(Step::Destroy)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 鍵の表は、番号ごとに一つの鍵を持つ模型と同じ。渡したハンドルは使い回さない。
    #[test]
    fn the_key_table_matches_a_model(steps in proptest::collection::vec(step(), 0..16)) {
        let mut keys = Keys::default();
        let mut given: Vec<u32> = Vec::new();
        let mut model: BTreeMap<u32, Held> = BTreeMap::new();
        for step in steps {
            match step {
                Step::Add(held) => {
                    let handle = keys.add(held.clone()).expect("渡せる");
                    prop_assert!(!given.contains(&handle));
                    given.push(handle);
                    model.insert(handle, held);
                }
                Step::Put(at, held) => {
                    if let Some(&handle) = given.get(at) {
                        keys.put(handle, held.clone());
                        model.insert(handle, held);
                    }
                }
                Step::Destroy(at) => {
                    if let Some(&handle) = given.get(at) {
                        prop_assert_eq!(keys.destroy(handle), model.remove(&handle).is_some());
                    }
                }
            }
            for handle in &given {
                prop_assert_eq!(keys.key(*handle), model.get(handle).cloned());
            }
        }
    }

    /// アルゴリズムの名前は字が同じなら分かり、ASCII の大文字と小文字だけの違いは別に答える。
    #[test]
    fn a_name_is_known_or_differs_only_in_case(pick in 0usize..4, lowered in proptest::collection::vec(any::<bool>(), 10), extra in 0u16..3) {
        let (text, algorithm) = [("RSA", Algorithm::Rsa), ("ECDSA_P256", P256), ("ECDSA_P384", Algorithm::Ecdsa { curve: Curve::P384 }), ("ECDSA_P521", Algorithm::Ecdsa { curve: Curve::P521 })][pick];
        let mut name: Vec<u16> = text.bytes().zip(lowered).map(|(byte, lower)| u16::from(if lower { byte.to_ascii_lowercase() } else { byte })).collect();
        let exact = name == wide(text);
        prop_assert_eq!(algorithm_named(&name), Some(if exact { Named::Known(algorithm) } else { Named::OtherCase }));
        name.push(extra.saturating_add(0x78));
        prop_assert_eq!(algorithm_named(&name), None);
    }

    /// 保管の提供者の名前は、公開鍵の名前に鍵の合意の名前を足したもの。
    #[test]
    fn stored_names_add_the_agreements(pick in 0usize..8, lower: bool) {
        let text = ["RSA", "RSA_SIGN", "ECDSA_P256", "ECDSA_P384", "ECDH_P256", "ECDH_P384", "ECDH_P521", "XYZ"][pick];
        let asked: Vec<u16> = if lower { text.to_ascii_lowercase() } else { text.to_owned() }.encode_utf16().collect();
        let stored = stored_algorithm_named(&asked);
        if let Some(named) = algorithm_named(&asked) {
            prop_assert_eq!(stored, Some(named));
        } else {
            prop_assert_eq!(stored.is_some(), text.starts_with("ECDH_"));
        }
        if lower && stored.is_some() {
            prop_assert_eq!(stored, Some(Named::OtherCase));
        }
    }

    /// 鍵の BLOB とハッシュの名前は、表の字と同じときだけ分かる。
    #[test]
    fn blob_and_hash_names_are_exact(pick in 0usize..7, hash in 0usize..5, extra in 0u16..3) {
        let (text, kind) = [
            ("RSAPUBLICBLOB", BlobType::RsaPublic),
            ("ECCPUBLICBLOB", BlobType::EccPublic),
            ("PUBLICBLOB", BlobType::Public),
            ("RSAPRIVATEBLOB", BlobType::RsaPrivate),
            ("RSAFULLPRIVATEBLOB", BlobType::RsaFull),
            ("ECCPRIVATEBLOB", BlobType::EccPrivate),
            ("PRIVATEBLOB", BlobType::Private),
        ][pick];
        prop_assert_eq!(blob_type(&wide(text)), kind);
        prop_assert_eq!(blob_type(&wide(&text.to_ascii_lowercase())), BlobType::Other);
        let (text, digest) = [("MD5", Hash::Md5), ("SHA1", Hash::Sha1), ("SHA256", Hash::Sha256), ("SHA384", Hash::Sha384), ("SHA512", Hash::Sha512)][hash];
        let mut name = wide(text);
        prop_assert_eq!(Hash::named(&name), Some(digest));
        name.push(extra.saturating_add(0x78));
        prop_assert_eq!(Hash::named(&name), None);
        prop_assert_eq!(Hash::named(&wide(&text.to_ascii_lowercase())), None);
    }

    /// 仕上げていない鍵の断り方はアルゴリズムで決まり、長さによらない。
    #[test]
    fn a_pending_key_refuses_by_its_algorithm(steps in 8u32..256) {
        let rsa = Unfinished::begin(Algorithm::Rsa, Request { bits: steps.saturating_mul(64), flags: 0 }).unwrap().unwrap();
        prop_assert_eq!(rsa.sign_refusal(), INVALID_HANDLE);
        prop_assert_eq!(rsa.use_refusal(), Some(INVALID_HANDLE));
        let curve = Unfinished::begin(P256, Request { bits: 0, flags: 0 }).unwrap().unwrap().with_bits(steps);
        prop_assert_eq!(curve.sign_refusal(), INVALID_PARAMETER);
        prop_assert_eq!(curve.use_refusal(), None);
    }
}
