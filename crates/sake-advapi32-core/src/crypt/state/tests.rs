use proptest::prelude::*;
use sake_ordered::{BTreeMap, BTreeSet};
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
    /// どの順に開いて閉じても、開いているハンドルだけがその種類の関数に通る。NULL と提供者の解放で閉じたものは無効な引数で、
    /// 自分で閉じたものと種類の違うものは止まる。新しいハンドルは今までのどれとも違い、提供者の解放は作った物も閉じる。
    #[test]
    fn closed_handles_never_answer(ops in prop::collection::vec(op(), 1..40)) {
        let mut machine = Machine::new();
        let mut open: BTreeMap<u32, Kind> = BTreeMap::new();
        let mut known = vec![NONE];
        let mut released = BTreeSet::new();
        for op in ops {
            let pick = |at: usize| known.iter().copied().cycle().nth(at.checked_rem(known.len()).unwrap_or(0)).unwrap_or(NONE);
            let kind = |open: &BTreeMap<u32, Kind>, handle: Hcrypt| open.get(&handle.0).copied();
            let invalid = |released: &BTreeSet<u32>, handle: Hcrypt| handle == NONE || released.contains(&handle.0);
            let (done, passes, null, made) = match op {
                Op::Open => {
                    let provider = machine.provider();
                    (DONE, true, false, Some((provider, Kind::Provider)))
                }
                Op::Hash(provider) => {
                    let provider = pick(provider);
                    let done = crypt_create_hash(machine.crypto(), (provider, MD5, NONE, PLAIN, out()));
                    let passes = kind(&open, provider) == Some(Kind::Provider);
                    (done, passes, invalid(&released, provider), passes.then(|| (machine.handle(), Kind::Hash(provider))))
                }
                Op::Key(provider, hash) => {
                    let (provider, hash) = (pick(provider), pick(hash));
                    let done = crypt_derive_key(machine.crypto(), (provider, AlgorithmId(0x6801), hash, PLAIN, out()));
                    let owner = kind(&open, provider) == Some(Kind::Provider);
                    let passes = owner && matches!(kind(&open, hash), Some(Kind::Hash(_)));
                    (done, passes, invalid(&released, provider) || owner && invalid(&released, hash), passes.then(|| (machine.handle(), Kind::Key(provider))))
                }
                Op::DestroyHash(hash) => {
                    let hash = pick(hash);
                    let passes = matches!(kind(&open, hash), Some(Kind::Hash(_)));
                    if passes {
                        open.remove(&hash.0);
                    }
                    (crypt_destroy_hash(machine.crypto(), (hash,)), passes, invalid(&released, hash), None)
                }
                Op::DestroyKey(key) => {
                    let key = pick(key);
                    let passes = matches!(kind(&open, key), Some(Kind::Key(_)));
                    if passes {
                        open.remove(&key.0);
                    }
                    (crypt_destroy_key(machine.crypto(), (key,)), passes, invalid(&released, key), None)
                }
                Op::Release(provider, flagged) => {
                    let provider = pick(provider);
                    let passes = kind(&open, provider) == Some(Kind::Provider);
                    let null = invalid(&released, provider);
                    let done = crypt_release_context(machine.crypto(), (provider, Flags(u32::from(flagged))));
                    if passes {
                        let made = |kind: &Kind| matches!(kind, Kind::Hash(owner) | Kind::Key(owner) if *owner == provider);
                        released.extend(open.iter().filter(|&(&handle, kind)| handle == provider.0 || made(kind)).map(|(&handle, _)| handle));
                        open.retain(|handle, _| !released.contains(handle));
                    }
                    // 旗 1 は、閉じた上で旗を断る。
                    let done = if passes && flagged && done == told(WinError::BAD_FLAGS) { DONE } else { done };
                    (done, passes, null, None)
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
