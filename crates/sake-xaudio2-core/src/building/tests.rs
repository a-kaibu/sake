//! 効果の列の読み書きと呼び出しの引数。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::*;
use crate::effects::Leaving;
use crate::engine::{Engine, Idling, Time};
use crate::quantum::Quantum;
use crate::voice::VoiceId;
use crate::voice::tests::pcm_source;

const DATA: u32 = 0x100;

fn memory() -> BTreeMap<u32, u8> {
    (DATA..DATA + 512).map(|at| (at, 0)).collect()
}

fn build() -> Build {
    let change = Change::new(Leaving::Replaced, Vec::new(), Vec::new());
    Build { engine: 1, voice: 2, change, enabled: Vec::new(), scratch: Block(DATA), channels: Channels::STEREO, rate: 48_000, frames: 480, after: After::Set }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn prop_chain_is_read(count in 0u32..40, outputs in 1u32..4, effect: u32) {
        let mut memory = memory();
        let mut guest = Guest::sole(&mut memory);
        let mut words = vec![count, DATA + 8];
        for _ in 0..count.min(LONGEST) {
            words.extend([effect, 1, outputs]);
        }
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        guest.write(Va::new(DATA), &bytes).expect("mapped");
        let read = listed(guest, &Meters::default(), Va::new(DATA), 2);
        match read {
            Ok(Reading::Empty) => prop_assert_eq!(count, 0),
            Ok(Reading::Chain(listed)) => prop_assert_eq!(listed.effects.len(), listed.enabled.len()),
            Err(Halt::Refused(_)) => prop_assert!(count > LONGEST || (count > 0 && outputs != 2)),
            Err(Halt::Fault(_)) => prop_assert!(false),
            other => prop_assert!(false, "{other:?}"),
        }
    }

    #[test]
    fn prop_effects_run_at_the_target_rate(flags: u32) {
        let mut engine = Engine::new(Quantum::Hundredth, Idling::Ticks);
        engine.add(VoiceId(5), pcm_source(flags), Time(0));
        let voice = pcm_source(flags);
        let rate = effect_rate(&engine, &voice);
        prop_assert_eq!(frames_at(&engine, rate), engine.quantum().frames(Rate::new(rate).expect("rate")).0);
        prop_assert_eq!(frames_at(&engine, 0), 0);
    }

    #[test]
    fn prop_calls_are_prepared_and_answered(found: u32, result: u32, failed: u32) {
        let object = Object(core::num::NonZeroU32::MIN);
        let calls = [Call::Query { on: object, face: Face::Effect }, Call::Query { on: object, face: Face::Parameters }, Call::Properties { on: object }, Call::Release { on: object }, Call::Unlock { on: object }, Call::Reset { on: object }];
        let build = build();
        for call in calls {
            let mut memory = memory();
            let invoke = prepare(Guest::sole(&mut memory), &build, call).expect("mapped");
            prop_assert_eq!(invoke.object, 1);
            Guest::sole(&mut memory).write(Va::new(DATA + OUT_AT), &found.to_le_bytes()).expect("mapped");
            let (answer, block) = answered(Guest::sole(&mut memory), &build, call, result).expect("mapped");
            match call {
                Call::Query { .. } => prop_assert_eq!(matches!(answer, Answer::Found(_)), found != 0 && succeeded(result)),
                Call::Properties { .. } => prop_assert_eq!(block.is_some(), found != 0 && succeeded(result)),
                Call::Release { .. } | Call::Lock { .. } | Call::Unlock { .. } | Call::Reset { .. } => prop_assert_eq!(block, None),
            }
        }
        prop_assert!(rack_after(&Done::Refused, Vec::new()).is_none());
        prop_assert!(rack_after(&Done::Failed(failed), Vec::new()).is_some());
        prop_assert!(rack_after(&Done::Built(Vec::new()), Vec::new()).is_some());
    }
}

