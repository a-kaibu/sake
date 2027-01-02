//! 用意を模型の上で呼ぶ。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, Flags, ValueType};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Operation, Step};

use super::super::tests::view;
use super::*;
use crate::wasapi::audio::Audio;
use crate::wasapi::format::mix;
use crate::wasapi::objects::Thing;

const CLIENT: u32 = 7;
const FORMAT: u32 = 0x100;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn prop_a_stream_is_prepared_once(length in 0u32..2_000_000, out_of_memory: bool) {
        let mut audio = Audio::default();
        audio.things.insert(CLIENT, Thing::Client);
        let mut memory = (FORMAT..FORMAT + 64).map(|at| (at, 0u8)).collect::<BTreeMap<_, _>>();
        Guest::sole(&mut memory).write(Va::new(FORMAT), &mix()).expect("mapped");
        let arguments = (ComObject(CLIENT), ValueType(0), Flags(0), LargeInteger(u64::from(length)), LargeInteger(0), Va::new(FORMAT), Va::new(0));
        let step = Initialize::start(view(&mut memory, &mut audio), arguments).expect("measured");
        let Step::Ask(Wanting::Pages(_), next) = step else { return Err(TestCaseError::fail("no pages")) };
        let base = if out_of_memory { 0 } else { 0x1000 };
        let step = resumed(view(&mut memory, &mut audio), next, base).expect("answered");
        if out_of_memory {
            let refused = matches!(step, Step::Done(answer) if answer.value == E_OUTOFMEMORY);
            prop_assert!(refused);
        } else {
            let Step::Ask(Wanting::Open { client, .. }, next) = step else { return Err(TestCaseError::fail("not opened")) };
            prop_assert_eq!(client, CLIENT);
            let step = resumed(view(&mut memory, &mut audio), next, 0).expect("answered");
            let cleared = matches!(step, Step::Done(answer) if answer.value == S_OK && answer.error.is_some());
            prop_assert!(cleared);
            let again = Initialize::start(view(&mut memory, &mut audio), arguments).expect("measured");
            let refused = matches!(again, Step::Done(answer) if answer.value == ALREADY_INITIALIZED);
            prop_assert!(refused);
        }
    }
}
