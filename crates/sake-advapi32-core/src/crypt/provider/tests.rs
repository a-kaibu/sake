use proptest::prelude::*;
use sake_num::host_len;
use sake_winapi::args::{Capacity, Flags, ProviderType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;

use super::{Name, Verdict, crypt_acquire_context_a, crypt_acquire_context_w, crypt_gen_random, crypt_release_context, rtl_gen_random, verdict};
use crate::crypt::testing::{CLEARED, DATA, DONE, Machine, NONE, NULL, OTHER, PLAIN, UNTOUCHED, out, stopped, told};
use crate::random::Stream;

/// 提供者の名前の引数。
fn name() -> impl Strategy<Value = Option<&'static str>> {
    prop::sample::select(vec![None, Some("Intel Hardware Cryptographic Service Provider"), Some("No Such Provider"), Some("Other"), Some("提供者")])
}

proptest! {
    /// 開くのは表の通りで、断りは受け取り先を変えない。知らない旗だけは 0 を書く。A 版は名前を、どちらの版も鍵の入れ物の名前を受けない。
    #[test]
    fn providers_open_as_the_verdict_says(name in name(), kind in prop::sample::select(vec![0u32, 1, 2, 22, 999, 1000]), flags in prop::sample::select(vec![0u32, 0xF000_0000, 0xF000_0001]), container: bool, wide: bool) {
        let mut machine = Machine::new();
        let at = if name.is_some() { OTHER } else { NULL };
        let units: Vec<u8> = name.into_iter().flat_map(str::encode_utf16).chain([0]).flat_map(u16::to_le_bytes).collect();
        machine.put(OTHER, &units);
        let args = (out(), if container { DATA } else { NULL }, at, ProviderType(kind), Flags(flags));
        let done = if wide { crypt_acquire_context_w(machine.crypto(), args) } else { crypt_acquire_context_a(machine.crypto(), args) };
        let named = match name {
            None => Some(Name::Default),
            Some("Intel Hardware Cryptographic Service Provider") if wide => Some(Name::Intel),
            Some("No Such Provider") if wide => Some(Name::Absent),
            Some(_) => None,
        };
        let written = machine.handle().0;
        match named.filter(|_| !container).and_then(|name| verdict(name, kind, flags)) {
            None => prop_assert!(stopped(&done) && written == UNTOUCHED),
            Some(Verdict::Open) => prop_assert!(done == CLEARED && written != UNTOUCHED && written != 0),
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
