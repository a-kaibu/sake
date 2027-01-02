use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{AlgorithmId, Flags, Hcrypt};
use sake_winapi::error::WinError;

use crate::crypt::cipher::crypt_destroy_key;
use crate::crypt::derive::crypt_derive_key;
use crate::crypt::hashes::{crypt_create_hash, crypt_destroy_hash};
use crate::crypt::provider::crypt_release_context;
use crate::crypt::testing::{DONE, MD5, Machine, NONE, PLAIN, UNTOUCHED, out, stopped, told};

/// 開いているものの種類と、作った提供者。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Provider,
    Hash(Hcrypt),
    Key(Hcrypt),
}

/// 一つの操作。数は、使うハンドルを今までのものから選ぶ。
#[derive(Clone, Copy, Debug)]
enum Op {
    Open,
    Hash(usize),
    Key(usize, usize),
    DestroyHash(usize),
    DestroyKey(usize),
    Release(usize, bool),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        Just(Op::Open),
        any::<usize>().prop_map(Op::Hash),
        any::<(usize, usize)>().prop_map(|(provider, hash)| Op::Key(provider, hash)),
        any::<usize>().prop_map(Op::DestroyHash),
        any::<usize>().prop_map(Op::DestroyKey),
        any::<(usize, bool)>().prop_map(|(provider, flagged)| Op::Release(provider, flagged)),
    ]
}

proptest! {
    /// どの順に開いて閉じても、開いているハンドルだけがその種類の関数に通る。NULL は無効な引数で、閉じたものと種類の違うものは止まる。
    /// 新しいハンドルは今までのどれとも違い、開いた物の残る提供者は閉じられない。
    #[test]
    fn closed_handles_never_answer(ops in prop::collection::vec(op(), 1..40)) {
        let mut machine = Machine::new();
        let mut open: BTreeMap<u32, Kind> = BTreeMap::new();
        let mut known = vec![NONE];
        for op in ops {
            let pick = |at: usize| known.iter().copied().cycle().nth(at.checked_rem(known.len()).unwrap_or(0)).unwrap_or(NONE);
            let kind = |open: &BTreeMap<u32, Kind>, handle: Hcrypt| open.get(&handle.0).copied();
            let (done, passes, null, made) = match op {
                Op::Open => {
                    let provider = machine.provider();
                    (DONE, true, false, Some((provider, Kind::Provider)))
                }
                Op::Hash(provider) => {
                    let provider = pick(provider);
                    let done = crypt_create_hash(machine.crypto(), (provider, MD5, NONE, PLAIN, out()));
                    let passes = kind(&open, provider) == Some(Kind::Provider);
                    (done, passes, provider == NONE, passes.then(|| (machine.handle(), Kind::Hash(provider))))
                }
                Op::Key(provider, hash) => {
                    let (provider, hash) = (pick(provider), pick(hash));
                    let done = crypt_derive_key(machine.crypto(), (provider, AlgorithmId(0x6801), hash, PLAIN, out()));
                    let owner = kind(&open, provider) == Some(Kind::Provider);
                    let passes = owner && matches!(kind(&open, hash), Some(Kind::Hash(_)));
                    (done, passes, provider == NONE || owner && hash == NONE, passes.then(|| (machine.handle(), Kind::Key(provider))))
                }
                Op::DestroyHash(hash) => {
                    let hash = pick(hash);
                    let passes = matches!(kind(&open, hash), Some(Kind::Hash(_)));
                    if passes {
                        open.remove(&hash.0);
                    }
                    (crypt_destroy_hash(machine.crypto(), (hash,)), passes, hash == NONE, None)
                }
                Op::DestroyKey(key) => {
                    let key = pick(key);
                    let passes = matches!(kind(&open, key), Some(Kind::Key(_)));
                    if passes {
                        open.remove(&key.0);
                    }
                    (crypt_destroy_key(machine.crypto(), (key,)), passes, key == NONE, None)
                }
                Op::Release(provider, flagged) => {
                    let provider = pick(provider);
                    let busy = open.values().any(|kind| matches!(kind, Kind::Hash(owner) | Kind::Key(owner) if *owner == provider));
                    let passes = kind(&open, provider) == Some(Kind::Provider) && !busy;
                    let done = crypt_release_context(machine.crypto(), (provider, Flags(u32::from(flagged))));
                    if passes {
                        open.remove(&provider.0);
                    }
                    // 旗 1 は、閉じた上で旗を断る。
                    let done = if passes && flagged && done == told(WinError::BAD_FLAGS) { DONE } else { done };
                    (done, passes, provider == NONE, None)
                }
            };
            if passes {
                prop_assert!(done.is_ok_and(|answer| answer.value == 1), "{:?} {:?}", op, done);
            } else if null {
                prop_assert_eq!(done, told(WinError::INVALID_PARAMETER));
            } else {
                prop_assert!(stopped(&done), "{:?} {:?}", op, done);
            }
            if let Some((handle, kind)) = made {
                prop_assert!(!known.contains(&handle) && handle.0 != UNTOUCHED);
                known.push(handle);
                open.insert(handle.0, kind);
            }
        }
    }
}
