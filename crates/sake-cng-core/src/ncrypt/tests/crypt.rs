//! 暗号化・復号・鍵の合意の性質の試験。

use proptest::prelude::*;

use super::wide;
use crate::ncrypt::agreement::{Agreeing, Deriving, Parameter};
use crate::ncrypt::crypt::{Crypting, Direction, Gate, Given, OaepInfo, dangling_label};
use crate::ncrypt::{Creation, Flagged, Import, NcryptKeys, SUCCESS};
use crate::storage::{BAD_FLAGS, INVALID_HANDLE, INVALID_PARAMETER};
use crate::{BlobType, Key};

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
