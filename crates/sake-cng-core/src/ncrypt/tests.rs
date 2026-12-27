//! ncrypt の鍵の表の性質。ハンドルの生き死には集合の模型と、署名は同じ鍵の確かめと比べる。

use proptest::prelude::*;
use sake_ordered::{BTreeMap, BTreeSet};

use super::agreement::{Agreeing, Deriving, Parameter};
use super::crypt::{Crypting, Direction, Gate, Given, OaepInfo, dangling_label};
use super::named::{BAD_KEYSET, EXISTS, KeyName, Lookup, Walking, walk_refusal};
use super::{Creation, Export, Flagged, Import, NcryptKeys, Signing, Verification, SUCCESS};
use crate::storage::{BAD_FLAGS, INVALID_HANDLE, INVALID_PARAMETER, NOT_SUPPORTED, NULL_REF};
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

/// 置き場の模型の一手。名前は 3 つ、側は利用者か機械。
#[derive(Debug, Clone)]
enum Act {
    Create { name: usize, machine: bool, overwrite: bool },
    Finalize(usize),
    Open { name: usize, machine: bool },
    Delete(usize),
    Free(usize),
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        (0usize..3, any::<bool>(), any::<bool>()).prop_map(|(name, machine, overwrite)| Act::Create { name, machine, overwrite }),
        (0usize..6).prop_map(Act::Finalize),
        (0usize..3, any::<bool>()).prop_map(|(name, machine)| Act::Open { name, machine }),
        (0usize..6).prop_map(Act::Delete),
        (0usize..6).prop_map(Act::Free),
    ]
}

/// 名前の付いた鍵のハンドルの模型。
#[derive(Debug, Clone, Copy)]
struct Handle {
    at: u32,
    place: (bool, usize),
    finalized: bool,
    live: bool,
}

/// `side` の一覧を終わりまで読んだ名前。
fn walked(keys: &mut NcryptKeys, side: u32) -> Vec<KeyName> {
    keys.start_walk(Walking { state: 1, flags: side });
    let mut found = Vec::new();
    while let Some(Some(one)) = keys.walk(1) {
        found.push(one);
    }
    found
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 名前の付いた鍵の置き場は、側と小文字の名前で引く表と同じ。
    #[test]
    fn named_keys_match_a_model(acts in proptest::collection::vec(act(), 0..14)) {
        let names = [wide("alpha"), wide("Beta"), wide("gamma")];
        let asked = [wide("ALPHA"), wide("beta"), wide("Gamma")];
        let mut keys = NcryptKeys::default();
        let mut handles: Vec<Handle> = Vec::new();
        let mut store: BTreeMap<(bool, usize), ()> = BTreeMap::new();
        for act in acts {
            match act {
                Act::Create { name, machine, overwrite } => {
                    let flags = if machine { 0x20 } else { 0 } | if overwrite { 0x80 } else { 0 };
                    let answer = keys.create(Creation { algorithm: Some(&wide("ECDSA_P256")), name: Some(&names[name]), spec: 0, flags });
                    if !overwrite && store.contains_key(&(machine, name)) {
                        prop_assert_eq!(answer, Some(Err(EXISTS)));
                    } else {
                        let Some(Ok(at)) = answer else { return Err(TestCaseError::fail("create")) };
                        handles.push(Handle { at, place: (machine, name), finalized: false, live: true });
                    }
                }
                Act::Finalize(index) => {
                    let Some(handle) = handles.get_mut(index).filter(|handle| handle.live && !handle.finalized) else { continue };
                    let made = keys.finalize(Flagged { handle: handle.at, flags: 0 }, [9; 32]);
                    prop_assert!(made.is_some());
                    handle.finalized = true;
                    store.insert(handle.place, ());
                }
                Act::Open { name, machine } => {
                    let flags = if machine { 0x20 } else { 0 };
                    let answer = keys.open(Lookup { name: Some(&asked[name]), spec: 0, flags });
                    if store.contains_key(&(machine, name)) {
                        let Some(Ok(at)) = answer else { return Err(TestCaseError::fail("open")) };
                        handles.push(Handle { at, place: (machine, name), finalized: true, live: true });
                    } else {
                        prop_assert_eq!(answer, Some(Err(BAD_KEYSET)));
                    }
                }
                Act::Delete(index) => {
                    let Some(handle) = handles.get_mut(index) else { continue };
                    let answer = keys.delete(Flagged { handle: handle.at, flags: 0 });
                    let expected = if !handle.live {
                        INVALID_HANDLE
                    } else if handle.finalized && store.remove(&handle.place).is_none() {
                        BAD_KEYSET
                    } else {
                        handle.live = false;
                        SUCCESS
                    };
                    prop_assert_eq!(answer, expected);
                }
                Act::Free(index) => {
                    let Some(handle) = handles.get_mut(index) else { continue };
                    prop_assert_eq!(keys.free(handle.at), handle.live);
                    handle.live = false;
                }
            }
            for side in [false, true] {
                let listed = walked(&mut keys, if side { 0x20 } else { 0 });
                let expected: Vec<Vec<u16>> = store.keys().filter(|(machine, _)| *machine == side).map(|&(_, name)| names[name].clone()).collect();
                prop_assert_eq!(listed.iter().map(|one| one.name.clone()).collect::<Vec<_>>(), expected);
            }
        }
        keys.end_walk(1);
        prop_assert_eq!(keys.walk(1), None);
    }

    /// 一覧は知らない旗と範囲を断る。
    #[test]
    fn a_walk_refuses_other_flags_and_a_scope(flags in any::<u32>(), scoped in any::<bool>()) {
        let known = flags & !0x60 == 0;
        let expected = if !known { Some(BAD_FLAGS) } else if scoped { Some(INVALID_PARAMETER) } else { None };
        prop_assert_eq!(walk_refusal(flags, scoped), expected);
    }

    /// 一覧の一つの並びは、見出しの番地が文字列を指す。
    #[test]
    fn a_key_name_block_points_at_its_strings(name in "[a-z]{0,8}", spec in 0u32..3, base in 0u32..0x7000_0000) {
        let one = KeyName { name: wide(&name), algorithm: "RSA", spec };
        let Some(block) = one.block(base) else { return Err(TestCaseError::fail("block")) };
        let word = |at: usize| block.get(at..at.saturating_add(4)).and_then(|bytes| bytes.first_chunk::<4>()).map(|bytes| u32::from_le_bytes(*bytes));
        prop_assert_eq!(word(8), Some(spec));
        prop_assert_eq!(word(12), Some(0));
        for (pointer, text) in [(0, name.as_str()), (4, "RSA")] {
            let start = word(pointer).and_then(|at| usize::try_from(at.wrapping_sub(base)).ok());
            let wanted: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            prop_assert_eq!(start.and_then(|start| block.get(start..start.saturating_add(wanted.len()))), Some(wanted.as_slice()));
        }
    }
}

/// 取り込んだ 512 ビットの RSA の秘密鍵の表と、そのハンドル。
fn imported() -> Option<(u32, NcryptKeys)> {
    let blob = Key::generate_rsa(512, [2; 32])?.export(BlobType::RsaPrivate, Some(1024))?.bytes?;
    let mut keys = NcryptKeys::default();
    let handle = keys.import(Import { kind: Some(&wide("RSAPRIVATEBLOB")), blob: Some(&blob), flags: 0 })?.result.ok()?;
    Some((handle, keys))
}

fn oaep_info(hash: &str, label: &[u8]) -> Given {
    Given::Oaep(OaepInfo { hash: Some(wide(hash)), label: label.to_vec() })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

    #[test]
    fn what_is_sealed_opens(data in prop::collection::vec(any::<u8>(), 1..23), seed: [u8; 32], mode in 0..3_u8, room in 0..70_usize) {
        let pair = imported();
        prop_assert!(pair.is_some());
        let Some((handle, keys)) = pair else { return Ok(()) };
        let (flags, info) = match mode {
            0 => (2, Given::Null),
            1 => (4, oaep_info("SHA1", b"tag")),
            _ => (1, Given::Null),
        };
        let data = if mode == 2 { std::iter::once(0).chain(data.iter().copied().cycle()).take(64).collect() } else { data };
        let request = Crypting { direction: Direction::Encrypt, flags, input: &data, info: &info, room: Some(64) };
        let sealed = keys.crypt(handle, request, seed).and_then(|answer| answer.output.bytes);
        prop_assert_eq!(sealed.as_ref().map(Vec::len), Some(64));
        let sealed = sealed.unwrap_or_default();
        let request = Crypting { direction: Direction::Decrypt, flags, input: &sealed, info: &info, room: Some(64) };
        let opened = keys.crypt(handle, request, seed).and_then(|answer| answer.output.bytes);
        prop_assert_eq!(opened, Some(data.clone()));
        let small = keys.crypt(handle, Crypting { room: Some(room), ..request }, seed).map(|answer| answer.output);
        let fits = room >= data.len();
        prop_assert_eq!(small.as_ref().map(|output| output.status == SUCCESS), Some(fits));
        let written = small.and_then(|output| output.bytes).map_or(0, |bytes| bytes.len());
        prop_assert!(written <= room);
    }

    #[test]
    fn gates_refuse_before_reading(flags: u32, present: bool, junk: u32) {
        let pair = imported();
        prop_assert!(pair.is_some());
        let Some((handle, keys)) = pair else { return Ok(()) };
        let gate = keys.gate(Flagged { handle, flags }, present);
        if flags & 0x10 != 0 {
            prop_assert_eq!(gate, Gate::Refused { status: INVALID_PARAMETER, on_key: true });
        } else if !present {
            prop_assert_eq!(gate, Gate::Unread);
        } else if flags & 0x2f == 0 {
            prop_assert_eq!(gate, Gate::Refused { status: BAD_FLAGS, on_key: true });
        }
        if junk != handle {
            prop_assert_eq!(keys.gate(Flagged { handle: junk, flags }, present), Gate::Refused { status: INVALID_HANDLE, on_key: false });
        }
        prop_assert_eq!(dangling_label(flags).is_some(), flags & !0x40 == 4);
    }
}

/// 仕上げた ECDH P-256 の鍵二つを持つ表。
fn agreeing(seeds: [[u8; 32]; 2]) -> Option<([u32; 2], NcryptKeys)> {
    let mut keys = NcryptKeys::default();
    let mut handles = [0; 2];
    for (handle, seed) in handles.iter_mut().zip(seeds) {
        *handle = keys.create(Creation { algorithm: Some(&wide("ECDH_P256")), name: None, spec: 0, flags: 0 })?.ok()?;
        keys.finalize(Flagged { handle: *handle, flags: 0 }, seed)?;
    }
    Some((handles, keys))
}

/// `secret` から "TRUNCATE"・"HASH"・"HMAC" (`kind` の順) で作るときの引数。
fn deriving<'a>(name: &'a [u16], parameters: &'a [Parameter], kind: usize, room: Option<usize>) -> Deriving<'a> {
    Deriving { kdf: Some(name), parameters, flags: u32::from(kind == 2), room }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    #[test]
    fn both_sides_agree(first: [u8; 32], second: [u8; 32]) {
        let built = agreeing([first, second]);
        prop_assert!(built.is_some());
        let Some(([a, b], mut keys)) = built else { return Ok(()) };
        let ab = keys.agree(Agreeing { private: a, public: b, flags: 0 }).and_then(|agreed| agreed.secret);
        let ba = keys.agree(Agreeing { private: b, public: a, flags: 0 }).and_then(|agreed| agreed.secret);
        prop_assert!(ab.is_some() && ba.is_some() && ab != ba);
        let (Some(ab), Some(ba)) = (ab, ba) else { return Ok(()) };
        let name = wide("TRUNCATE");
        let request = deriving(&name, &[], 0, Some(64));
        let left = keys.derive(ab, true, request).and_then(|answer| answer.bytes);
        prop_assert_eq!(left.as_ref().map(Vec::len), Some(32));
        prop_assert_eq!(left, keys.derive(ba, true, request).and_then(|answer| answer.bytes));
        prop_assert!(!keys.released(ab));
        prop_assert!(keys.free(ab));
        prop_assert!(keys.released(ab));
        prop_assert!(!keys.free(ab));
        prop_assert!(!keys.released(ba) && !keys.released(a));
        let gone = keys.derive(ab, true, request).map(|answer| answer.status);
        prop_assert_eq!(gone, Some(INVALID_HANDLE));
    }

    #[test]
    fn derived_bytes_are_cut_to_the_room(first: [u8; 32], second: [u8; 32], kind in 0..3_usize, room in 1..80_usize) {
        let built = agreeing([first, second]);
        prop_assert!(built.is_some());
        let Some(([a, b], mut keys)) = built else { return Ok(()) };
        let secret = keys.agree(Agreeing { private: a, public: b, flags: 0 }).and_then(|agreed| agreed.secret);
        prop_assert!(secret.is_some());
        let Some(secret) = secret else { return Ok(()) };
        let name = wide(["TRUNCATE", "HASH", "HMAC"].get(kind).copied().unwrap_or("HASH"));
        let asked = keys.derive(secret, true, deriving(&name, &[], kind, None));
        let length = asked.as_ref().and_then(|answer| answer.length);
        prop_assert_eq!(length, Some(if kind == 0 { 32 } else { 20 }));
        prop_assert!(asked.and_then(|answer| answer.bytes).is_none());
        let whole = keys.derive(secret, true, deriving(&name, &[], kind, Some(80))).and_then(|answer| answer.bytes).unwrap_or_default();
        let cut = keys.derive(secret, true, deriving(&name, &[], kind, Some(room))).and_then(|answer| answer.bytes).unwrap_or_default();
        let kept = whole.len().min(room);
        prop_assert_eq!(cut.len(), kept);
        let expected = if kind == 0 { whole.get(whole.len().saturating_sub(kept)..) } else { whole.get(..kept) };
        prop_assert_eq!(Some(cut.as_slice()), expected);
    }
}
