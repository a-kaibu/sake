use proptest::prelude::*;

use super::{Asked, Change, Job};
use crate::signal::Signal;

#[derive(Clone, Copy, Debug)]
enum Step {
    Stop(u32),
    Resume,
    Ask(bool, bool),
    Reported,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![(19..=22_u32).prop_map(Step::Stop), Just(Step::Resume), any::<(bool, bool)>().prop_map(|(stops, continues)| Step::Ask(stops, continues)), Just(Step::Reported)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn each_change_is_told_once(steps in proptest::collection::vec(step(), 0..24)) {
        let mut job = Job::default();
        let (mut halted, mut pending) = (None, None);
        for step in steps {
            match step {
                Step::Stop(number) => {
                    let signal = Signal::numbered(number).unwrap();
                    prop_assert_eq!(job.stop(signal), halted.is_none());
                    if halted.is_none() {
                        (halted, pending) = (Some(signal), Some(Change::Stopped(signal)));
                    }
                }
                Step::Resume => {
                    prop_assert_eq!(job.resume(), halted.is_some());
                    if halted.take().is_some() {
                        pending = Some(Change::Continued);
                    }
                }
                Step::Ask(stops, continues) => {
                    let wanted = pending.filter(|change| match change {
                        Change::Stopped(_) => stops,
                        Change::Continued => continues,
                    });
                    prop_assert_eq!(job.unreported(Asked { stops, continues }), wanted);
                }
                Step::Reported => {
                    job.reported();
                    pending = None;
                }
            }
            prop_assert_eq!(job.halted(), halted);
        }
    }

    #[test]
    fn changes_are_told_apart(number in 19..=22_u32) {
        let signal = Signal::numbered(number).unwrap();
        prop_assert_eq!(Change::Stopped(signal).word(), number.saturating_mul(256).saturating_add(127));
        prop_assert_eq!(Change::Stopped(signal).child(), (5, number));
        prop_assert_eq!(Change::Continued.word(), 0xFFFF);
        prop_assert_eq!(Change::Continued.child(), (6, 18));
    }
}
