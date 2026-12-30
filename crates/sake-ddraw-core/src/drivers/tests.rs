//! 列挙の性質。比べる相手は、旗と呼び返しの答えから数えた装置の数。

use proptest::prelude::*;

use super::*;

const LISTING: Listing = Listing { page: CodePage::Western, monitor: 0x0001_0001 };

/// 呼び返しが順に `answers` を返すときに渡された装置の説明と、最後の答え。
fn run(callback: u32, context: u32, flags: u32, answers: [u32; 2]) -> (Vec<Vec<Argument>>, u32) {
    let mut calls = Vec::new();
    let mut step = EnumerateExA::start(LISTING, (Va::new(callback), Param(context), Flags(flags))).unwrap();
    for value in answers {
        match step {
            Step::Done(_) => break,
            Step::Ask(call, next) => {
                calls.push(call.args);
                step = EnumerateExA::resume(LISTING, next, Returned { value, blocks: Vec::new() }).unwrap();
            }
        }
    }
    let Step::Done(answer) = step else { panic!("装置は二つまで") };
    (calls, answer.value)
}

/// 旗の受ける値と、その外を混ぜる。
fn flags() -> impl Strategy<Value = u32> {
    prop_oneof![0..8u32, any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn extended_enumeration_offers_one_or_two_devices(callback in prop_oneof![Just(0u32), 1..u32::MAX], context: u32, flags in flags(), first in prop_oneof![Just(0u32), any::<u32>()]) {
        let (calls, answer) = run(callback, context, flags, [first, 1]);
        let refused = callback == 0 || flags > 7;
        let devices = match (refused, flags % 2 == 1 && first != 0) {
            (true, _) => 0,
            (false, false) => 1,
            (false, true) => 2,
        };
        prop_assert_eq!(calls.len(), devices);
        prop_assert_eq!(answer, if refused { DDERR_INVALIDPARAMS } else { DD_OK });
        for args in &calls {
            prop_assert_eq!(args.len(), 5);
            prop_assert_eq!(&args[3], &Argument::Value(context));
        }
        if let Some(second) = calls.get(1) {
            prop_assert_eq!(&second[0], &Argument::Block(ATTACHED_GUID.to_vec()));
            prop_assert_eq!(&second[4], &Argument::Value(LISTING.monitor));
        }
    }

    #[test]
    fn plain_enumeration_offers_the_first_device_once(callback: u32, context: u32, value: u32) {
        match EnumerateA::start(LISTING, (Va::new(callback), Param(context))).unwrap() {
            Step::Done(answer) => prop_assert_eq!((callback, answer.value), (0, DDERR_INVALIDPARAMS)),
            Step::Ask(call, ()) => {
                prop_assert_eq!(call.target, callback);
                prop_assert_eq!(call.args.len(), 4);
                let done = EnumerateA::resume(LISTING, (), Returned { value, blocks: Vec::new() }).unwrap();
                prop_assert_eq!(done, Step::Done(Answer::new(DD_OK)));
            }
        }
    }

    #[test]
    fn wide_enumerations_call_nothing(callback in prop_oneof![Just(0u32), any::<u32>()]) {
        let answer = enumerate_w(LISTING, (Va::new(callback), Va::new(0))).unwrap();
        prop_assert_eq!(answer.value, if callback == 0 { DDERR_INVALIDPARAMS } else { DDERR_UNSUPPORTED });
    }
}
