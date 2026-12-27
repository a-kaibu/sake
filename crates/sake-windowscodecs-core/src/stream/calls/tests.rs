use proptest::prelude::*;
use sake_winapi::args::{ComObject, Flags, Offset};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::cases::WindowscodecsCase;

/// 流れの物。
const THIS: ComObject = ComObject(0x1000);

struct One(bool);

impl Streams for One {
    fn initialized(&self, at: u32) -> Option<bool> {
        (at == THIS.0).then_some(self.0)
    }
}

fn value(answer: Result<Answer, Halt>) -> Result<u32, Halt> {
    answer.map(|answer| answer.value)
}

/// Commit のほかの方法の答え。
fn never(streams: &One, this: ComObject) -> [Result<u32, Halt>; 5] {
    let state = || State { streams };
    let zero = Offset(0);
    [
        value(set_size(state(), (this, zero, zero))),
        value(copy_to(state(), (this, this, zero, zero, Va::new(0), Va::new(0)))),
        value(revert(state(), (this,))),
        value(lock_region(state(), (this, zero, zero, zero, zero, Flags(0)))),
        value(clone_stream(state(), (this, Va::new(0)))),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// Commit だけが初期化を見る。どの方法も流れでない物では止まる。
    #[test]
    fn only_commit_answers_by_the_state(begun in any::<bool>(), flags in any::<u32>(), other in any::<u32>()) {
        let streams = One(begun);
        let committed = value(commit(State { streams: &streams }, (THIS, Flags(flags))));
        prop_assert_eq!(committed, Ok(if begun { 0 } else { 0x8898_2f0c }));
        prop_assert!(never(&streams, THIS).into_iter().all(|answer| answer == Ok(0x8000_4001)));
        prop_assume!(other != THIS.0);
        let stopped = Err(Halt::Refused(WindowscodecsCase::NotWicObject.into()));
        prop_assert_eq!(value(commit(State { streams: &streams }, (ComObject(other), Flags(flags)))), stopped);
        prop_assert!(never(&streams, ComObject(other)).into_iter().all(|answer| answer == stopped));
    }
}
