//! mutex の試験: 持った回数だけ持ち主の番号を積んだ模型に、乱数で作った呼び出しの列を同じ順に当てる。

use super::{Gave, Mutex, Refused, Taken};
use proptest::prelude::*;

/// 並べた呼び出し。
#[derive(Clone, Copy, Debug)]
enum Op {
    /// 持ち主なら重ねて持ち、持ち主が無ければ合図を取る。他は待ち始める。
    Lock(u32),
    Release(u32),
    Exit(u32),
    Leave,
}

/// 三つのスレッドの呼び出し (同じ番号が何度も出るように狭くする)。
fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (1u32..4).prop_map(Op::Lock),
        3 => (1u32..4).prop_map(Op::Release),
        1 => (1u32..4).prop_map(Op::Exit),
        1 => Just(Op::Leave),
    ]
}

/// 模型: 持った回数だけ持ち主を積む。
#[derive(Default)]
struct Model {
    held: Vec<u32>,
    abandoned: bool,
    waiting: usize,
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn calls_match_the_stack_model(first in prop::option::of(1u32..4), signal: u64, ops in prop::collection::vec(op(), 0..40)) {
        let mut mutex = Mutex::new(signal, first);
        let mut model = Model { held: first.into_iter().collect(), ..Model::default() };
        for op in ops {
            match op {
                Op::Lock(me) => match model.held.last().copied() {
                    Some(owner) if owner == me => {
                        prop_assert_eq!(mutex.hold_again(), Some(()));
                        model.held.push(me);
                    }
                    Some(_) => {
                        prop_assert_eq!(mutex.enter_wait(), Some(()));
                        model.waiting = model.waiting.saturating_add(1);
                    }
                    None => {
                        let expected = if model.abandoned { Taken::Abandoned } else { Taken::Released };
                        prop_assert_eq!(mutex.take(me), expected);
                        model.abandoned = false;
                        model.held.push(me);
                    }
                },
                Op::Release(me) => {
                    let expected = if model.held.last() == Some(&me) {
                        model.held.pop();
                        Ok(if model.held.is_empty() { Gave::Freed } else { Gave::Held })
                    } else {
                        Err(Refused::NotOwner)
                    };
                    prop_assert_eq!(mutex.release(me), expected);
                }
                Op::Exit(id) => {
                    let owned = model.held.contains(&id);
                    prop_assert_eq!(mutex.abandon(id), owned);
                    if owned {
                        model.held.clear();
                        model.abandoned = true;
                    }
                }
                Op::Leave => {
                    let left = model.waiting.checked_sub(1);
                    prop_assert_eq!(mutex.leave_wait(), left.map(drop));
                    model.waiting = left.unwrap_or(0);
                }
            }
            for thread in 1..4 {
                prop_assert_eq!(mutex.held_by(thread), model.held.contains(&thread));
            }
            prop_assert_eq!(mutex.waited(), model.waiting != 0);
            prop_assert_eq!(mutex.signal(), signal);
        }
    }

    #[test]
    fn the_count_does_not_wrap(me: u32, below in 0u32..3) {
        let mut mutex = Mutex::new((), Some(me));
        mutex.recursion = u32::MAX.saturating_sub(below);
        for _ in 0..below {
            prop_assert_eq!(mutex.hold_again(), Some(()));
        }
        prop_assert_eq!(mutex.hold_again(), None);
        prop_assert_eq!(mutex.recursion, u32::MAX);
    }
}
