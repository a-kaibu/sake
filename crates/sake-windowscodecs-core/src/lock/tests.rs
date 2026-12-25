//! 据え付けの性質。持っている据え付けを並べた小さなモデルに、同じ呼び出しを同じ順に当てる。

use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert_eq, prop_oneof, proptest};

use super::{Access, Locks};
use crate::refusal::Refusal;

/// 旗の語。
fn flags() -> impl Strategy<Value = u32> {
    prop_oneof![0..4u32, Just(u32::MAX), Just(0xFFFF_FFFC), any::<u32>()]
}

/// 呼び出し: 旗の語で据え付けるか、持っている一つを外す。
fn calls() -> impl Strategy<Value = Vec<Option<u32>>> {
    proptest::collection::vec(proptest::option::of(flags()), 0..30)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 書く据え付けは一つだけで、読むだけの据え付けとは並ばない。外せば数が戻る。
    #[test]
    fn a_writer_stands_alone(calls in calls()) {
        let mut locks = Locks::Free;
        let mut held: Vec<bool> = Vec::new();
        for call in calls {
            match call {
                None => {
                    if held.pop().is_some() {
                        locks = locks.unlocked();
                    }
                }
                Some(flags) => {
                    let access = Access::of(flags);
                    prop_assert_eq!(access.is_ok(), flags % 4 != 0);
                    let Ok(access) = access else { continue };
                    let writes = flags % 4 >= 2;
                    let free = held.is_empty() || (!writes && held.iter().all(|held| !held));
                    match locks.locked(access) {
                        Ok(after) => {
                            prop_assert_eq!(free, true);
                            locks = after;
                            held.push(writes);
                        }
                        Err(refused) => prop_assert_eq!((refused, free), (Refusal::AlreadyLocked, false)),
                    }
                }
            }
            let expected = match held.as_slice() {
                [] => (0, false),
                [true] => (1, true),
                readers => (readers.len(), false),
            };
            let found = match locks {
                Locks::Free => (0, false),
                Locks::Exclusive => (1, true),
                Locks::Shared(count) => (usize::try_from(count.get()).unwrap_or(0), false),
            };
            prop_assert_eq!(found, expected);
        }
    }
}
