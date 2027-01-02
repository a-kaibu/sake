use proptest::prelude::*;
use sake_num::host_len;
use sake_winapi::args::{AlgorithmId, Capacity, Flags, ProviderType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;

use super::{Name, Suite, Verdict, crypt_acquire_context_a, crypt_acquire_context_w, crypt_gen_random, crypt_release_context, rtl_gen_random, verdict};
use crate::crypt::testing::{CLEARED, DATA, DONE, Machine, NONE, NULL, OTHER, PLAIN, UNTOUCHED, out, stopped, told};
use crate::random::Stream;

/// 提供者の名前の引数。
fn name() -> impl Strategy<Value = Option<&'static str>> {
    prop::sample::select(vec![None, Some("Intel Hardware Cryptographic Service Provider"), Some("No Such Provider"), Some("Other"), Some("提供者"), Some("Microsoft Strong Cryptographic Provider"), Some("microsoft base cryptographic provider v1.0"), Some("Microsoft Enhanced Cryptographic Provider v1.0"), Some("Microsoft Enhanced RSA and AES Cryptographic Provider")])
}

proptest! {
    /// 開くのは表の通りで、断りは受け取り先を変えない。知らない旗だけは 0 を書く。A 版は機械に無い名前を、どちらの版も鍵の入れ物の名前を受けない。
    #[test]
    fn providers_open_as_the_verdict_says(name in name(), kind in prop::sample::select(vec![0u32, 1, 2, 22, 24, 999, 1000]), flags in prop::sample::select(vec![0u32, 0xF000_0000, 0xF000_0001, 0xF000_0040]), container: bool, wide: bool) {
        let mut machine = Machine::new();
        let at = if name.is_some() { OTHER } else { NULL };
        let units: Vec<u8> = if wide {
            name.into_iter().flat_map(str::encode_utf16).chain([0]).flat_map(u16::to_le_bytes).collect()
        } else {
            name.into_iter().flat_map(str::bytes).chain([0]).collect()
        };
        machine.put(OTHER, &units);
        let args = (out(), if container { DATA } else { NULL }, at, ProviderType(kind), Flags(flags));
        let done = if wide { crypt_acquire_context_w(machine.crypto(), args) } else { crypt_acquire_context_a(machine.crypto(), args) };
        let named = match name {
            None => Some(Name::Default),
            Some("Intel Hardware Cryptographic Service Provider") if wide => Some(Name::Intel),
            Some("No Such Provider") if wide => Some(Name::Absent),
            Some("Microsoft Strong Cryptographic Provider") => Some(Name::Installed(Suite::Strong)),
            Some("microsoft base cryptographic provider v1.0") => Some(Name::Installed(Suite::Base)),
            Some("Microsoft Enhanced Cryptographic Provider v1.0") => Some(Name::Installed(Suite::Enhanced)),
            Some("Microsoft Enhanced RSA and AES Cryptographic Provider") => Some(Name::Installed(Suite::Aes)),
            Some(_) => None,
        };
        let written = machine.handle().0;
        match named.filter(|_| !container).and_then(|name| verdict(name, kind, flags)) {
            None => prop_assert!(stopped(&done) && written == UNTOUCHED),
            Some(Verdict::Open(_)) => prop_assert!(done == CLEARED && written != UNTOUCHED && written != 0),
            Some(Verdict::Refuse(error)) => prop_assert!(done == told(error) && written == UNTOUCHED),
            Some(Verdict::BadFlags) => prop_assert!(done == told(WinError::BAD_FLAGS) && written == 0),
        }
    }

    /// 乱数は、どちらの関数で取っても一つの並びの続き。大きさ 0 は番地を見ず、書けない受け取り先は並びを進めない。
    #[test]
    fn random_bytes_continue_the_stream(calls in prop::collection::vec((0u32..100, any::<bool>()), 1..8)) {
        let mut machine = Machine::new();
        let provider = machine.provider();
        let mut used = 0;
        for (length, named) in calls {
            let mut call = |at: Va| if named { crypt_gen_random(machine.crypto(), (provider, Capacity(length), at)) } else { rtl_gen_random(machine.crypto(), (at, Capacity(length))) };
            let far = call(Va::new(0xFFFF_0000));
            let untouched = length == 0;
            prop_assert_eq!((far == DONE, stopped(&far)), (untouched, !untouched));
            prop_assert_eq!(call(DATA), DONE);
            let drawn = Stream::CryptoApi.draw(used, host_len(length));
            prop_assert_eq!(machine.bytes(DATA, host_len(length)), drawn.bytes);
            used = drawn.used;
        }
        prop_assert_eq!(crypt_gen_random(machine.crypto(), (NONE, Capacity(4), DATA)), told(WinError::INVALID_PARAMETER));
    }
}

/// 共通の鍵は RSA_FULL か RSA_AES の提供者が自分の種類のハッシュから作り、RSA の鍵の組は RSA_FULL の提供者だけが作る。署名の確かめは
/// 種類の違う提供者の鍵とハッシュを混ぜない。
#[test]
fn key_operations_stop_outside_the_measured_provider() {
    let mut machine = Machine::new();
    let strong = machine.provider();
    assert_eq!(crypt_acquire_context_a(machine.crypto(), (out(), NULL, NULL, ProviderType(24), Flags(0xF000_0000))), CLEARED);
    let aes = machine.handle();
    let weak = machine.hash(aes, crate::crypt::testing::MD5, b"");
    let derived = |machine: &mut Machine, provider| crate::crypt::derive::crypt_derive_key(machine.crypto(), (provider, AlgorithmId(0x6801), weak, PLAIN, out()));
    assert_eq!(derived(&mut machine, aes), DONE);
    assert!(stopped(&derived(&mut machine, strong)));
    assert!(stopped(&crate::crypt::pairs::crypt_gen_key(machine.crypto(), (aes, AlgorithmId(1), PLAIN, out()))));
    assert!(crate::crypt::pairs::crypt_gen_key(machine.crypto(), (strong, AlgorithmId(1), PLAIN, out())).is_ok_and(|answer| answer.value == 1));
    let pair = machine.handle();
    let mixed = crate::crypt::public::crypt_verify_signature(machine.crypto(), (weak, DATA, Capacity(4), pair, NULL, PLAIN));
    assert!(stopped(&mixed));
}

#[test]
fn a_provider_closes_once_and_last() {
    let mut machine = Machine::new();
    let provider = machine.provider();
    let hash = machine.hash(provider, crate::crypt::testing::MD5, b"");
    assert!(stopped(&crypt_release_context(machine.crypto(), (provider, PLAIN))));
    assert_eq!(crate::crypt::hashes::crypt_destroy_hash(machine.crypto(), (hash,)), DONE);
    assert!(stopped(&crypt_release_context(machine.crypto(), (provider, Flags(2)))));
    assert_eq!(crypt_release_context(machine.crypto(), (provider, Flags(1))), told(WinError::BAD_FLAGS));
    assert!(stopped(&crypt_release_context(machine.crypto(), (provider, PLAIN))));
    assert_eq!(crypt_release_context(machine.crypto(), (NONE, PLAIN)), told(WinError::INVALID_PARAMETER));
}
