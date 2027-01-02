use proptest::prelude::*;
use sake_winapi::args::{AlgorithmId, Bool32, Capacity, Flags, Hcrypt, InfoClass};
use sake_winapi::error::WinError;

use super::{crypt_decrypt, crypt_encrypt};
use crate::crypt::derive::crypt_derive_key;
use crate::crypt::params::crypt_get_key_param;
use crate::crypt::hashes::crypt_get_hash_param;
use crate::crypt::testing::{CLEARED, DATA, DONE, MD5, Machine, NONE, NULL, OTHER, PLAIN, SHA1, SIZE, out, stopped, told};

/// CALG_RC4。
const RC4: AlgorithmId = AlgorithmId(0x6801);

/// 秘密 `secret` から作った、旗 `flags` の鍵。
fn key(machine: &mut Machine, provider: Hcrypt, secret: &[u8], flags: u32) -> Hcrypt {
    let hash = machine.hash(provider, SHA1, secret);
    assert_eq!(crypt_derive_key(machine.crypto(), (provider, RC4, hash, Flags(flags), out())), DONE);
    machine.handle()
}

/// ハッシュ `hash` の値。
fn value(machine: &mut Machine, hash: Hcrypt) -> Vec<u8> {
    machine.set(SIZE, 64);
    assert_eq!(crypt_get_hash_param(machine.crypto(), (hash, InfoClass(2), OTHER, SIZE, PLAIN)), DONE);
    machine.bytes(OTHER, 20)
}

proptest! {
    /// 平文を塊に分けて暗号にし、同じ塊で復号すると元に戻る。途中のハッシュは、どちらでも平文のハッシュ。最後の塊で列は始めに戻る。
    #[test]
    fn a_message_survives_any_cut(secret in prop::collection::vec(any::<u8>(), 0..30), flags in prop::sample::select(vec![0u32, 1, 4, 40 << 16, 40 << 16 | 0x10, 56 << 16 | 4]), parts in prop::collection::vec(prop::collection::vec(any::<u8>(), 1..60), 1..5)) {
        let mut machine = Machine::new();
        let provider = machine.provider();
        let key = key(&mut machine, provider, &secret, flags);
        let (sealed_hash, opened_hash) = (machine.hash(provider, SHA1, b""), machine.hash(provider, SHA1, b""));
        let whole = parts.concat();
        let plain_hash = machine.hash(provider, SHA1, &whole);
        let last = parts.len().saturating_sub(1);
        let mut sealed = Vec::new();
        for (at, part) in parts.iter().enumerate() {
            let size = machine.put(DATA, part);
            machine.set(SIZE, size.0);
            prop_assert_eq!(crypt_encrypt(machine.crypto(), (key, sealed_hash, Bool32(u32::from(at == last)), PLAIN, DATA, SIZE, size)), DONE);
            sealed.push(machine.bytes(DATA, part.len()));
        }
        // 塊の境は列に見えない。
        let size = machine.put(DATA, &whole);
        machine.set(SIZE, size.0);
        prop_assert_eq!(crypt_encrypt(machine.crypto(), (key, NONE, Bool32(1), PLAIN, DATA, SIZE, size)), DONE);
        prop_assert_eq!(machine.bytes(DATA, whole.len()), sealed.concat());
        for (at, (part, sealed)) in parts.iter().zip(&sealed).enumerate() {
            let size = machine.put(DATA, sealed);
            machine.set(SIZE, size.0);
            prop_assert_eq!(crypt_decrypt(machine.crypto(), (key, opened_hash, Bool32(u32::from(at == last)), PLAIN, DATA, SIZE)), CLEARED);
            prop_assert_eq!(&machine.bytes(DATA, part.len()), part);
        }
        let expected = value(&mut machine, plain_hash);
        prop_assert_eq!(value(&mut machine, sealed_hash), expected.clone());
        prop_assert_eq!(value(&mut machine, opened_hash), expected);
    }

    /// 足りない受け取り先は、データを変えずに断る。列は最後の塊のときだけ始めに戻り、進むことは無い。
    #[test]
    fn a_short_receiver_only_rewinds(length in 1u32..50, short in 1u32..50, advanced in 0usize..20, last: bool) {
        let mut machine = Machine::new();
        let provider = machine.provider();
        let key = key(&mut machine, provider, b"secret", 0);
        let seal = |machine: &mut Machine, plain: &[u8], last: bool| {
            let size = machine.put(DATA, plain);
            machine.set(SIZE, size.0);
            assert_eq!(crypt_encrypt(machine.crypto(), (key, NONE, Bool32(u32::from(last)), PLAIN, DATA, SIZE, size)), DONE);
            machine.bytes(DATA, plain.len())
        };
        let stream = seal(&mut machine, &[0; 60], true);
        seal(&mut machine, &vec![0; advanced], false);
        machine.set(SIZE, length);
        machine.put(DATA, &[7; 60]);
        let room = Capacity(length.saturating_sub(short));
        prop_assert_eq!(crypt_encrypt(machine.crypto(), (key, NONE, Bool32(u32::from(last)), PLAIN, DATA, SIZE, room)), told(WinError::MORE_DATA));
        prop_assert_eq!((machine.word(SIZE), machine.bytes(DATA, 60)), (length, vec![7; 60]));
        let from = if last { 0 } else { advanced };
        prop_assert_eq!(Some(&seal(&mut machine, &[0; 30], false)[..]), stream.get(from..).and_then(|rest| rest.get(..30)));
    }
}

#[test]
fn an_ended_hash_refuses_before_encrypting_and_after_decrypting() {
    let mut machine = Machine::new();
    let provider = machine.provider();
    let key = key(&mut machine, provider, b"secret", 0);
    let hash = machine.hash(provider, SHA1, b"");
    value(&mut machine, hash);
    machine.set(SIZE, 4);
    machine.put(DATA, &[7; 4]);
    assert_eq!(crypt_encrypt(machine.crypto(), (key, hash, Bool32(1), PLAIN, DATA, SIZE, Capacity(4))), told(WinError::BAD_HASH_STATE));
    assert_eq!(machine.bytes(DATA, 4), [7; 4]);
    assert_eq!(crypt_decrypt(machine.crypto(), (key, hash, Bool32(1), PLAIN, DATA, SIZE)), told(WinError::BAD_HASH_STATE));
    assert_ne!(machine.bytes(DATA, 4), [7; 4]);
    machine.set(SIZE, 0);
    assert_eq!(crypt_decrypt(machine.crypto(), (key, NONE, Bool32(1), PLAIN, DATA, SIZE)), told(WinError::BAD_LEN));
    assert!(stopped(&crypt_decrypt(machine.crypto(), (key, NONE, Bool32(1), PLAIN, NULL, SIZE))));
    assert!(stopped(&crypt_encrypt(machine.crypto(), (key, hash, Bool32(1), PLAIN, NULL, SIZE, Capacity(0)))));
    assert_eq!(crypt_encrypt(machine.crypto(), (key, NONE, Bool32(1), Flags(0x1234), DATA, SIZE, Capacity(4))), told(WinError::BAD_FLAGS));
}

#[test]
fn a_refused_algorithm_clears_the_receiver() {
    let mut machine = Machine::new();
    let provider = machine.provider();
    let hash = machine.hash(provider, MD5, b"secret");
    assert_eq!(crypt_derive_key(machine.crypto(), (provider, MD5, hash, PLAIN, out())), told(WinError::BAD_ALGID));
    assert_eq!(machine.handle(), NONE);
    machine.set(crate::crypt::testing::OUT, 5);
    assert!(stopped(&crypt_derive_key(machine.crypto(), (provider, AlgorithmId(1), hash, PLAIN, out()))));
    assert_eq!(machine.handle(), Hcrypt(5));
}

#[test]
fn parameters_refuse_in_order() {
    let mut machine = Machine::new();
    let provider = machine.provider();
    let key = key(&mut machine, provider, b"secret", 40 << 16);
    machine.set(SIZE, 3);
    assert_eq!(crypt_get_key_param(machine.crypto(), (key, InfoClass(9), DATA, NULL, Flags(1))), told(WinError::INVALID_PARAMETER));
    assert_eq!(crypt_get_key_param(machine.crypto(), (key, InfoClass(0x1000), DATA, SIZE, Flags(1))), told(WinError::BAD_FLAGS));
    assert_eq!(crypt_get_key_param(machine.crypto(), (key, InfoClass(0x1000), DATA, SIZE, PLAIN)), told(WinError::BAD_TYPE));
    assert!(stopped(&crypt_get_key_param(machine.crypto(), (key, InfoClass(1), DATA, SIZE, PLAIN))));
    assert_eq!(crypt_get_key_param(machine.crypto(), (key, InfoClass(9), DATA, SIZE, PLAIN)), told(WinError::MORE_DATA));
    assert_eq!(crypt_get_key_param(machine.crypto(), (key, InfoClass(9), DATA, SIZE, PLAIN)), DONE);
    assert_eq!(machine.word(DATA), 40);
}
