use sake_winapi::word::Word;
use proptest::prelude::*;
use sake_num::host_len;
use sake_winapi::args::{AlgorithmId, Capacity, Flags, Hcrypt, InfoClass};
use sake_winapi::error::WinError;

use super::{crypt_export_key, crypt_import_key};
use crate::crypt::pairs::crypt_gen_key;
use crate::crypt::testing::{DATA, DONE, Machine, NONE, NULL, OTHER, PLAIN, SIZE, UNTOUCHED, out, stopped, told};

/// 512 ビットの公開鍵の並び。
fn blob(exchange: bool, modulus: &[u8]) -> Vec<u8> {
    let mut blob = vec![6, 2, 0, 0];
    for word in [if exchange { 0xA400_u32 } else { 0x2400 }, 0x3141_5352, 512, 65537] {
        blob.extend(word.to_le_bytes());
    }
    blob.extend(modulus);
    blob
}

proptest! {
    /// 読み込んだ並びは、入る受け取り先へそのまま書き出される。足りなければ大きさを答え、x64 だけが並びの頭の 8 バイトを残す。
    #[test]
    fn an_exported_key_imports_again(exchange: bool, modulus in prop::collection::vec(any::<u8>(), 64..=64), tail in 0usize..5, room in 0u32..100, word in prop::sample::select(&Word::EACH)) {
        let mut machine = Machine::new();
        machine.word = word;
        let provider = machine.provider();
        let blob = blob(exchange, &modulus);
        let size = machine.put(DATA, &[blob.clone(), vec![9; tail]].concat());
        prop_assert!(crypt_import_key(machine.crypto(), (provider, DATA, size, NONE, PLAIN, out())).is_ok_and(|answer| answer.value == 1));
        let key = machine.handle();
        machine.set(SIZE, room);
        let done = crypt_export_key(machine.crypto(), (key, NONE, InfoClass(6), PLAIN, OTHER, SIZE));
        if room >= 84 {
            prop_assert_eq!((done, machine.word(SIZE), machine.bytes(OTHER, 84)), (DONE, 84, blob));
        } else if word.is_wide() && room < 8 {
            prop_assert!(stopped(&done));
        } else {
            prop_assert_eq!((done, machine.word(SIZE)), (told(WinError::MORE_DATA), 84));
            let left = if word.is_wide() { blob.get(..8).map(<[u8]>::to_vec) } else { Some(vec![0xCC; 8]) };
            prop_assert_eq!(Some(machine.bytes(OTHER, 8)), left);
        }
        prop_assert_eq!(crypt_export_key(machine.crypto(), (key, NONE, InfoClass(6), PLAIN, NULL, SIZE)), DONE);
        prop_assert_eq!(machine.word(SIZE), 84);
    }
}

#[test]
fn a_refused_export_leaves_a_header() {
    for (word, left) in [(Word::Narrow, UNTOUCHED), (Word::Wide, 0x0207)] {
        let mut machine = Machine::new();
        machine.word = word;
        let provider = machine.provider();
        let size = machine.put(DATA, &blob(false, &[0xA5; 64]));
        assert!(crypt_import_key(machine.crypto(), (provider, DATA, size, NONE, PLAIN, out())).is_ok());
        let public = machine.handle();
        assert_eq!(crypt_export_key(machine.crypto(), (public, NONE, InfoClass(7), PLAIN, OTHER, SIZE)), told(WinError::BAD_KEY_STATE));
        assert_eq!(machine.word(OTHER), left);
        assert_eq!(crypt_export_key(machine.crypto(), (public, NONE, InfoClass(7), PLAIN, OTHER, NULL)), told(WinError::INVALID_PARAMETER));
        assert!(stopped(&crypt_export_key(machine.crypto(), (public, public, InfoClass(6), PLAIN, OTHER, SIZE))));
        // 取り出せない鍵の組は、どちらの幅でも頭を残す。
        assert!(crypt_gen_key(machine.crypto(), (provider, AlgorithmId(2), Flags(512 << 16), out())).is_ok());
        let pair = machine.handle();
        machine.set(OTHER, UNTOUCHED);
        assert_eq!(crypt_export_key(machine.crypto(), (pair, NONE, InfoClass(7), PLAIN, OTHER, SIZE)), told(WinError::BAD_KEY_STATE));
        assert_eq!(machine.word(OTHER), 0x0207);
    }
}

#[test]
fn imports_refuse_in_order() {
    let mut machine = Machine::new();
    let provider = machine.provider();
    let good = blob(true, &[0xA5; 64]);
    let size = machine.put(DATA, &good);
    let mut import = |data, size, unwrap: Hcrypt, flags| crypt_import_key(machine.crypto(), (provider, data, size, unwrap, Flags(flags), out()));
    assert_eq!(import(NULL, size, provider, 0x1234), told(WinError::INVALID_PARAMETER));
    assert_eq!(import(DATA, Capacity(0), provider, 0x1234), told(WinError::INVALID_PARAMETER));
    assert!(stopped(&import(DATA, size, provider, 0x1234)));
    assert_eq!(import(DATA, size, NONE, 0x1234), told(WinError::BAD_FLAGS));
    assert_eq!(import(DATA, Capacity(size.0.saturating_sub(1)), NONE, 0), told(WinError::BAD_LEN));
    assert_eq!(machine.word(crate::crypt::testing::OUT), provider.0);
    assert_eq!(host_len(size.0), good.len());
}
