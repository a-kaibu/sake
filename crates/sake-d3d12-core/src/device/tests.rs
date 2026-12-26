//! 装置の規則の性質。アダプターの答え方と水準を乱数で作り、聞き方と断り方を確かめる。

use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};

use super::{Answer, Closed, Method, Next, Reach, Step, closed, increment, reach};

/// 答え。問い合わせごとに、成功と失敗と場違いな答えが混ざる。
fn answer() -> impl Strategy<Value = Answer<u16>> {
    prop_oneof![any::<u32>().prop_map(Answer::Pointer), any::<Option<u16>>().prop_map(Answer::Described), Just(Answer::Failed), Just(Answer::Released)]
}

/// 水準。装置の水準の近くと、どの値も。
fn level() -> impl Strategy<Value = u32> {
    prop_oneof![Just(0xB000), Just(0xB100), Just(0xC000), Just(0xC100), Just(0xC200), Just(0x1000), Just(0x100), 0xA000u32..0xD000, any::<u32>()]
}

/// `adapter` への聞き方を `answers` の順に答えたときの、呼んだオブジェクトと方法と、最後の次の一手。
fn run(adapter: u32, answers: &[Answer<u16>]) -> (Vec<(u32, Method)>, Option<Next<u16>>) {
    let mut step = Step::Adapter;
    let mut calls = Vec::new();
    for answer in answers {
        calls.push(step.call(adapter));
        match step.next(*answer) {
            Next::Call(next) => step = next,
            end @ (Next::NotAdapter | Next::Found(_) | Next::Unmeasured) => return (calls, Some(end)),
        }
    }
    (calls, None)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn asking_ends_within_seven_calls(adapter in any::<u32>(), answers in vec(answer(), 7)) {
        let (calls, end) = run(adapter, &answers);
        prop_assert!(end.is_some() && calls.len() <= 7);
    }

    #[test]
    fn a_dxgi_adapter_is_asked_in_the_measured_order(adapter in any::<u32>(), first in any::<u32>(), second in any::<u32>(), found in any::<Option<u16>>()) {
        let answers = [Answer::Pointer(first), Answer::Failed, Answer::Failed, Answer::Pointer(second), Answer::Described(found), Answer::Released, Answer::Released];
        let (calls, end) = run(adapter, &answers);
        prop_assert_eq!(end, Some(Next::Found(found)));
        let objects: Vec<u32> = calls.iter().map(|call| call.0).collect();
        prop_assert_eq!(objects, vec![adapter, adapter, adapter, adapter, second, second, first]);
        prop_assert_eq!(calls.iter().filter(|call| call.1 == Method::Release).count(), 2);
    }

    #[test]
    fn a_reset_device_closes_every_level(level in level()) {
        prop_assert_eq!(closed(true, level), Some(Closed::Reset));
        prop_assert_eq!(closed(false, level).is_none(), reach(level) == Reach::Reached);
    }

    #[test]
    fn only_four_heap_types_have_an_increment(kind in prop_oneof![0u32..8, any::<u32>()]) {
        prop_assert_eq!(increment(kind) != 0, kind < 4);
    }
}
