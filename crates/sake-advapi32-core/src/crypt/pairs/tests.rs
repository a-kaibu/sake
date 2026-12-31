use proptest::prelude::*;
use sake_winapi::args::{AlgorithmId, Capacity, Flags, Hcrypt, InfoClass};
use sake_winapi::error::WinError;

use super::{crypt_gen_key, crypt_get_user_key, crypt_sign_hash};
use crate::crypt::hashes::crypt_hash_data;
use crate::crypt::public::crypt_verify_signature;
use crate::crypt::testing::{DATA, DONE, MD5, Machine, NONE, NULL, OTHER, PLAIN, SHA1, SIZE, UNTOUCHED, out, stopped, told};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    /// 作った鍵の署名は、作ったときのハンドルでも入れ物から引いたハンドルでも確かめられ、違うデータでは確かめられない。
    #[test]
    fn a_signature_verifies_through_every_handle(exchange: bool, data in prop::collection::vec(any::<u8>(), 0..50), sha1: bool, bare in 0u32..2) {
        let mut machine = Machine::new();
        let provider = machine.provider();
        let number = if exchange { 1 } else { 2 };
        let algorithm = if sha1 { SHA1 } else { MD5 };
        prop_assert!(crypt_gen_key(machine.crypto(), (provider, AlgorithmId(number), Flags(512 << 16), out())).is_ok_and(|answer| answer.value == 1));
        let made = machine.handle();
        prop_assert_eq!(crypt_get_user_key(machine.crypto(), (provider, InfoClass(number), out())), DONE);
        let user = machine.handle();
        prop_assert_ne!(made, user);

        let hash = machine.hash(provider, algorithm, &data);
        machine.set(SIZE, 63);
        let sign = |machine: &mut Machine, to| crypt_sign_hash(machine.crypto(), (hash, InfoClass(number), NULL, Flags(bare), to, SIZE));
        prop_assert_eq!(sign(&mut machine, OTHER), told(WinError::MORE_DATA));
        prop_assert_eq!((machine.word(SIZE), machine.word(OTHER)), (64, UNTOUCHED));
        prop_assert_eq!(sign(&mut machine, NULL), DONE);
        // 大きさを尋ねただけのハッシュは、まだデータを足せる。
        prop_assert_eq!(crypt_hash_data(machine.crypto(), (hash, DATA, Capacity(1), PLAIN)), DONE);
        let first = machine.bytes(DATA, 1);
        prop_assert_eq!(sign(&mut machine, OTHER), DONE);
        prop_assert_eq!(crypt_hash_data(machine.crypto(), (hash, DATA, Capacity(1), PLAIN)), told(WinError::BAD_HASH_STATE));

        let signed = [data.clone(), first].concat();
        for key in [made, user] {
            let same = machine.hash(provider, algorithm, &signed);
            let verify = |machine: &mut Machine, hash: Hcrypt| crypt_verify_signature(machine.crypto(), (hash, OTHER, Capacity(64), key, NULL, Flags(bare)));
            prop_assert_eq!(verify(&mut machine, same), DONE);
            let other = machine.hash(provider, algorithm, &[&signed[..], &[1]].concat());
            prop_assert_eq!(verify(&mut machine, other), told(WinError::BAD_SIGNATURE));
        }
    }
}

#[test]
fn refusals_leave_the_receiver() {
    let mut machine = Machine::new();
    let provider = machine.provider();
    let hash = machine.hash(provider, MD5, b"");
    machine.set(crate::crypt::testing::OUT, 5);
    let mut generate = |algorithm, flags| crypt_gen_key(machine.crypto(), (provider, AlgorithmId(algorithm), Flags(flags), out()));
    assert_eq!(generate(2, 2), told(WinError::SILENT_CONTEXT));
    assert_eq!(generate(3, 0), told(WinError::BAD_ALGID));
    assert!(stopped(&generate(4, 0)));
    let mut user = |number| crypt_get_user_key(machine.crypto(), (provider, InfoClass(number), out()));
    assert_eq!(user(1), told(WinError::NO_KEY));
    assert_eq!(user(3), told(WinError::BAD_KEY));
    assert_eq!(machine.handle(), Hcrypt(5));
    let mut sign = |hash, number, flags, size| crypt_sign_hash(machine.crypto(), (hash, InfoClass(number), NULL, Flags(flags), NULL, size));
    assert_eq!(sign(NONE, 1, 0, SIZE), told(WinError::INVALID_PARAMETER));
    assert_eq!(sign(hash, 3, 0x1234, NULL), told(WinError::INVALID_PARAMETER));
    assert_eq!(sign(hash, 3, 0x1234, SIZE), told(WinError::BAD_FLAGS));
    assert_eq!(sign(hash, 3, 0, SIZE), told(WinError::BAD_ALGID));
    assert_eq!(sign(hash, 1, 0, SIZE), told(WinError::BAD_KEYSET));
}
