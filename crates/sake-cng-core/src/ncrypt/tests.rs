//! ncrypt の鍵の表の性質。ハンドルの生き死には集合の模型と、署名は同じ鍵の確かめと比べる。

mod crypt;
mod named;

use proptest::prelude::*;
use sake_ordered::BTreeSet;

use super::{Creation, Export, Flagged, Import, NcryptKeys, Signing, Verification, SUCCESS};
use crate::storage::{BAD_FLAGS, INVALID_HANDLE, NOT_SUPPORTED, NULL_REF};
use crate::{BlobType, InfoForm, Key, Padding};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 仕上げた ECDSA P-256 の鍵の表と、そのハンドル。鍵の生成は一度だけ。
fn finalized() -> Option<(u32, NcryptKeys)> {
    let mut keys = NcryptKeys::default();
    let handle = keys.create(Creation { algorithm: Some(&wide("ECDSA_P256")), name: None, spec: 0, flags: 0 })?.ok()?;
    keys.finalize(Flagged { handle, flags: 0 }, [7; 32])?;
    Some((handle, keys))
}

/// 公開の並び (仕上げた鍵のもの)。
fn public_blob() -> Vec<u8> {
    finalized()
        .and_then(|(handle, keys)| keys.export(handle, Export { kind: Some(&wide("ECCPUBLICBLOB")), room: Some(1024), flags: 0 }))
        .and_then(|output| output.bytes)
        .unwrap_or_default()
}

/// RSA の公開の並び。
fn rsa_blob() -> Vec<u8> {
    Key::generate_rsa(512, [1; 32])
        .and_then(|key| key.export(BlobType::RsaPublic, Some(1024)))
        .and_then(|output| output.bytes)
        .unwrap_or_default()
}

/// 表への操作。番号は渡したハンドルの何番目か。
#[derive(Debug, Clone, Copy)]
enum Step {
    Create,
    Import,
    Finalize(prop::sample::Index),
    Free(prop::sample::Index),
    Delete(prop::sample::Index, bool),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        Just(Step::Create),
        Just(Step::Import),
        any::<prop::sample::Index>().prop_map(Step::Finalize),
        any::<prop::sample::Index>().prop_map(Step::Free),
        (any::<prop::sample::Index>(), any::<bool>()).prop_map(|(at, bad)| Step::Delete(at, bad)),
    ]
}

fn kind() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec!["RSAPUBLICBLOB", "ECCPUBLICBLOB", "PUBLICBLOB", "RSAPRIVATEBLOB", "ECCPRIVATEBLOB", "PRIVATEBLOB", "RSAFULLPRIVATEBLOB", "NOPE"])
}

/// でたらめな並びと、見出しだけ本物の並びと、公開の並びを一か所変えたもの。
fn blob() -> impl Strategy<Value = Vec<u8>> {
    let magic = prop::sample::select(vec![0x3141_5352u32, 0x3241_5352, 0x3153_4345, 0x3253_4345, 0x3353_4345, 0x3653_4345]);
    prop_oneof![
        proptest::collection::vec(any::<u8>(), 0..64),
        (magic, proptest::collection::vec(any::<u8>(), 0..200)).prop_map(|(magic, rest)| [magic.to_le_bytes().to_vec(), rest].concat()),
        (any::<prop::sample::Index>(), any::<u8>(), 0usize..3).prop_map(|(at, value, extra)| {
            let mut blob = public_blob();
            let at = at.index(blob.len().max(1));
            if let Some(byte) = blob.get_mut(at) {
                *byte = value;
            }
            blob.resize(blob.len().saturating_add(extra), 0);
            blob
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 500, ..ProptestConfig::default() })]

    /// holds・pending・signs は、作った・読んだ・仕上げた・放したの記録と同じ。
    #[test]
    fn keys_match_a_set_model(steps in proptest::collection::vec(step(), 0..8)) {
        let blob = public_blob();
        let mut keys = NcryptKeys::default();
        let (mut handed, mut live, mut pending) = (Vec::new(), BTreeSet::new(), BTreeSet::new());
        for step in steps {
            let pick = |at: prop::sample::Index, handed: &[u32]| handed.get(at.index(handed.len().max(1))).copied().unwrap_or(5);
            match step {
                Step::Create => {
                    let Some(Ok(handle)) = keys.create(Creation { algorithm: Some(&wide("ECDSA_P256")), name: None, spec: 0, flags: 0 }) else { return Err(TestCaseError::fail("create")) };
                    prop_assert!(!handed.contains(&handle));
                    handed.push(handle);
                    live.insert(handle);
                    pending.insert(handle);
                }
                Step::Import => {
                    let Some(Ok(handle)) = keys.import(Import { kind: Some(&wide("ECCPUBLICBLOB")), blob: Some(&blob), flags: 0 }).map(|imported| imported.result) else { return Err(TestCaseError::fail("import")) };
                    prop_assert!(!handed.contains(&handle));
                    handed.push(handle);
                    live.insert(handle);
                }
                Step::Finalize(at) => {
                    let handle = pick(at, &handed);
                    let Some(answer) = keys.finalize(Flagged { handle, flags: 0 }, [3; 32]) else { return Err(TestCaseError::fail("finalize")) };
                    prop_assert_eq!(answer.on_key, live.contains(&handle));
                    prop_assert_eq!(answer.output.status, if pending.remove(&handle) { SUCCESS } else { INVALID_HANDLE });
                }
                Step::Free(at) => {
                    let handle = pick(at, &handed);
                    pending.remove(&handle);
                    prop_assert_eq!(keys.free(handle), live.remove(&handle));
                }
                Step::Delete(at, bad) => {
                    let handle = pick(at, &handed);
                    let expected = if bad {
                        BAD_FLAGS
                    } else if live.remove(&handle) {
                        pending.remove(&handle);
                        SUCCESS
                    } else {
                        INVALID_HANDLE
                    };
                    prop_assert_eq!(keys.delete(Flagged { handle, flags: u32::from(bad) }), expected);
                }
            }
            for &handle in &handed {
                prop_assert_eq!(keys.holds(handle), live.contains(&handle));
                prop_assert_eq!(keys.pending(handle), pending.contains(&handle));
                // 仕上げて作った鍵だけが秘密の部分を持つ。読んだ鍵は公開の部分だけ。
                prop_assert!(!keys.signs(handle) || (live.contains(&handle) && !pending.contains(&handle)));
            }
        }
    }

    #[test]
    fn creation_answers_by_flags_and_name(name in prop_oneof![Just("RSA"), Just("ECDSA_P384"), Just("rsa"), Just("NOPE"), Just("")], flags in prop_oneof![Just(0u32), Just(0x40), Just(0xE0), any::<u32>()], null in any::<bool>()) {
        let name = wide(name);
        let algorithm = (!null).then_some(name.as_slice());
        let answer = NcryptKeys::default().create(Creation { algorithm, name: None, spec: 0, flags });
        let expected = if null {
            Some(Err(NULL_REF))
        } else if flags & !0xE0 != 0 {
            Some(Err(BAD_FLAGS))
        } else if name == wide("RSA") || name == wide("ECDSA_P384") {
            Some(Ok(()))
        } else {
            Some(Err(NOT_SUPPORTED))
        };
        prop_assert_eq!(answer.map(|answer| answer.map(|_| ())), expected);
    }

    /// どの種類と並びにも答えが決まり、読めた鍵の公開の並びは読み直せる。
    #[test]
    fn any_import_is_answered(kind in kind(), blob in blob(), flags in prop_oneof![Just(0u32), Just(1), Just(8), any::<u32>()]) {
        let mut keys = NcryptKeys::default();
        let answer = keys.import(Import { kind: Some(&wide(kind)), blob: Some(&blob), flags }).map(|imported| imported.result);
        match answer {
            Some(Ok(handle)) => {
                prop_assert!(keys.holds(handle));
                let exported = keys.export(handle, Export { kind: Some(&wide("PUBLICBLOB")), room: Some(4096), flags: 0 });
                let Some(public) = exported.and_then(|output| output.bytes) else { return Err(TestCaseError::fail("export")) };
                let again = keys.import(Import { kind: Some(&wide("PUBLICBLOB")), blob: Some(&public), flags: 0 }).map(|imported| imported.result);
                prop_assert!(matches!(again, Some(Ok(_))));
            }
            Some(Err(status)) => prop_assert_ne!(status, SUCCESS),
            None => {}
        }
    }

    #[test]
    fn private_parts_are_never_written(kind in kind(), room in proptest::option::of(0usize..300), flags in prop_oneof![Just(0u32), Just(0x40), any::<u32>()]) {
        let Some((handle, keys)) = finalized() else { return Err(TestCaseError::fail("key")) };
        if let Some(output) = keys.export(handle, Export { kind: Some(&wide(kind)), room, flags })
            && let Some(bytes) = output.bytes
        {
            prop_assert_eq!(bytes, public_blob());
            prop_assert_eq!(output.status, SUCCESS);
        }
    }

    #[test]
    fn the_info_is_read_only_for_a_ready_rsa_key(flags in prop_oneof![Just(0u32), Just(2), Just(8), Just(0x40), Just(0x42), Just(0x48), any::<u32>()]) {
        let Some((handle, keys)) = finalized() else { return Err(TestCaseError::fail("key")) };
        prop_assert_eq!(keys.info_form(Flagged { handle, flags }), InfoForm::Unread);
        let mut rsa = NcryptKeys::default();
        let Some(Ok(pending)) = rsa.create(Creation { algorithm: Some(&wide("RSA")), name: None, spec: 0, flags: 0 }) else { return Err(TestCaseError::fail("create")) };
        prop_assert_eq!(rsa.info_form(Flagged { handle: pending, flags }), InfoForm::Unread);
        let Some(Ok(ready)) = rsa.import(Import { kind: Some(&wide("RSAPUBLICBLOB")), blob: Some(&rsa_blob()), flags: 0 }).map(|imported| imported.result) else { return Err(TestCaseError::fail("import")) };
        let expected = match flags & !0x40 {
            2 => InfoForm::Pkcs1,
            8 => InfoForm::Pss,
            _ => InfoForm::Unread,
        };
        prop_assert_eq!(rsa.info_form(Flagged { handle: ready, flags }), expected);
    }

    /// 署名は同じ鍵で確かめられ、ハッシュを変えると確かめられない。
    #[test]
    fn a_finalized_key_signs_what_it_verifies(hash in proptest::collection::vec(any::<u8>(), 32), seed in any::<[u8; 32]>(), silent in any::<bool>()) {
        let Some((handle, keys)) = finalized() else { return Err(TestCaseError::fail("key")) };
        let flags = if silent { 0x40 } else { 0 };
        let signed = keys.sign(handle, Signing { padding: Padding::None, flags, hash: &hash, room: Some(64) }, seed);
        let Some(signature) = signed.and_then(|answer| answer.output.bytes) else { return Err(TestCaseError::fail("sign")) };
        prop_assert_eq!(keys.verify(handle, Verification { padding: Padding::None, flags, hash: &hash, signature: &signature }), Some(SUCCESS));
        let other: Vec<u8> = hash.iter().map(|byte| !byte).collect();
        prop_assert_ne!(keys.verify(handle, Verification { padding: Padding::None, flags, hash: &other, signature: &signature }), Some(SUCCESS));
    }
}
