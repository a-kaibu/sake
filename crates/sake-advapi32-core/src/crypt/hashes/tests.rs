use md5::{Digest as _, Md5};
use proptest::prelude::*;
use sake_winapi::args::{AlgorithmId, Capacity, Flags, InfoClass};
use sake_winapi::error::WinError;
use sha1::Sha1;

use super::{crypt_create_hash, crypt_get_hash_param, crypt_hash_data};
use crate::crypt::testing::{CLEARED, DATA, DONE, MD5, Machine, NONE, NULL, OTHER, PLAIN, SHA1, SIZE, out, stopped, told};

proptest! {
    /// データをどう分けて足しても、値は全体の MD5 か SHA-1。最後のエラーを 0 にするのはプロセスの最初のハッシュだけ。
    #[test]
    fn a_hash_does_not_see_how_the_data_was_cut(parts in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..90), 0..5), sha1: bool) {
        let mut machine = Machine::new();
        let provider = machine.provider();
        let algorithm = if sha1 { SHA1 } else { MD5 };
        let args = (provider, algorithm, NONE, PLAIN, out());
        prop_assert_eq!(crypt_create_hash(machine.crypto(), args), CLEARED);
        prop_assert_eq!(crypt_create_hash(machine.crypto(), args), DONE);
        let hash = machine.handle();
        for part in &parts {
            let size = machine.put(DATA, part);
            prop_assert_eq!(crypt_hash_data(machine.crypto(), (hash, DATA, size, PLAIN)), DONE);
        }
        let whole = parts.concat();
        let value = if sha1 { Sha1::digest(&whole).to_vec() } else { Md5::digest(&whole).to_vec() };
        for _ in 0..2 {
            machine.set(SIZE, 64);
            prop_assert_eq!(crypt_get_hash_param(machine.crypto(), (hash, InfoClass(2), OTHER, SIZE, PLAIN)), DONE);
            prop_assert_eq!(machine.bytes(OTHER, value.len()), value.clone());
        }
    }

    /// 項目の値は、入る受け取り先にだけ書かれ、要る大きさは必ず書かれる。もうデータを足せなくなるのは、値を渡せた後だけ。
    #[test]
    fn only_a_delivered_value_ends_the_hash(which in 0u32..6, room in 0u32..40, asks: bool, sha1: bool) {
        let mut machine = Machine::new();
        let provider = machine.provider();
        let hash = machine.hash(provider, if sha1 { SHA1 } else { MD5 }, b"sake");
        machine.set(SIZE, room);
        let done = crypt_get_hash_param(machine.crypto(), (hash, InfoClass(which), if asks { NULL } else { OTHER }, SIZE, PLAIN));
        let need = match which {
            1 | 4 => 4,
            2 if sha1 => 20,
            2 => 16,
            _ => {
                prop_assert!(stopped(&done));
                return Ok(());
            }
        };
        let fits = room >= need;
        prop_assert_eq!(done, if asks || fits { DONE } else { told(WinError::MORE_DATA) });
        prop_assert_eq!(machine.word(SIZE), need);
        prop_assert_eq!(machine.bytes(OTHER, 4) == [0xCC; 4], asks || !fits);
        let ended = which == 2 && !asks && fits;
        prop_assert_eq!(crypt_hash_data(machine.crypto(), (hash, NULL, Capacity(0), PLAIN)), DONE);
        prop_assert_eq!(crypt_hash_data(machine.crypto(), (hash, DATA, Capacity(4), PLAIN)), if ended { told(WinError::BAD_HASH_STATE) } else { DONE });
    }
}

#[test]
fn unmeasured_hashes_stop() {
    let mut machine = Machine::new();
    let provider = machine.provider();
    let hash = machine.hash(provider, MD5, b"");
    for args in [(provider, AlgorithmId(0x8002), NONE, PLAIN, out()), (provider, MD5, hash, PLAIN, out()), (provider, MD5, NONE, Flags(1), out())] {
        assert!(stopped(&crypt_create_hash(machine.crypto(), args)));
    }
    assert!(stopped(&crypt_hash_data(machine.crypto(), (hash, DATA, Capacity(1), Flags(1)))));
    assert_eq!(crypt_create_hash(machine.crypto(), (NONE, MD5, NONE, PLAIN, out())), told(WinError::INVALID_PARAMETER));
}
