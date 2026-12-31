//! 声を尋ねる方法。

use kome::Instant;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};

use super::*;
use crate::args::EffectIndex;
use crate::voice::VoiceId;
use crate::engine::{Engine, Time};
use crate::engine::Idling;
use crate::quantum::Quantum;
use crate::state::Generation;
use crate::units::{Channels, Rate};

const MASTER: u32 = 100;
const SUBMIX: u32 = 200;
const ENGINE: u32 = 1;
const OUT: u32 = 0x100;

fn instance() -> Instance {
    let mut engine = Engine::new(Quantum::Hundredth, Idling::Ticks);
    let channels = Channels::new(2).expect("two");
    let rate = Rate::new(48_000).expect("rate");
    engine.add(VoiceId(MASTER), Voice::new(0, channels, rate, Vec::new(), Kind::Master), Time(0));
    engine.add(VoiceId(SUBMIX), Voice::new(0, channels, rate, Vec::new(), Kind::Submix { stage: 0 }), Time(0));
    Instance { refs: 1, unknown: None, engine, service: None, awaited: false, asked: Instant::ZERO, heard: BTreeMap::new(), generation: Generation::Current }
}

type Query = fn(Looking<'_>, (VoiceRef, Va)) -> Result<Answer, Halt>;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn prop_queries_answer(submix: bool, null: bool, count in 0u32..4, flags: u32) {
        let mut engines = BTreeMap::new();
        engines.insert(ENGINE, instance());
        let mut voices = BTreeMap::new();
        voices.insert(MASTER, ENGINE);
        voices.insert(SUBMIX, ENGINE);
        let mut memory: BTreeMap<u32, u8> = (OUT..OUT + 64).map(|at| (at, 0)).collect();
        let this = VoiceRef(if submix { SUBMIX } else { MASTER });
        let out = Va::new(if null { 0 } else { OUT });
        let queries: [Query; 6] = [get_voice_details, get_legacy_voice_details, get_filter_parameters, get_volume, get_legacy_state, get_frequency_ratio];
        prop_assert!(engines.values().all(|held| held.engine.voice(VoiceId(SUBMIX)).is_some_and(|voice| voice.send_to(MASTER).is_none())));
        for query in queries {
            let answer = query(Looking { guest: Guest::sole(&mut memory), engines: &engines, voices: &voices }, (this, out));
            prop_assert!(answer.is_ok() || matches!(answer, Err(Halt::Refused(_))));
        }
        let looked = |memory: &mut BTreeMap<u32, u8>, run: &mut dyn FnMut(Looking<'_>) -> Result<Answer, Halt>| {
            run(Looking { guest: Guest::sole(memory), engines: &engines, voices: &voices })
        };
        let answered = looked(&mut memory, &mut |view| get_channel_volumes(view, (this, ChannelCount(count), out)));
        prop_assert!(answered.is_ok());
        let answered = looked(&mut memory, &mut |view| get_output_filter_parameters(view, (this, VoiceRef(MASTER), out)));
        prop_assert!(answered.is_ok());
        let answered = looked(&mut memory, &mut |view| get_output_matrix(view, (this, VoiceRef(MASTER), ChannelCount(count), ChannelCount(count), out)));
        prop_assert!(answered.is_ok());
        let answered = looked(&mut memory, &mut |view| get_state(view, (this, out, StateFlags(flags))));
        prop_assert!(matches!(answered, Err(Halt::Refused(_))));
        let answered = looked(&mut memory, &mut |view| get_channel_mask(view, (this, Va::new(OUT))));
        prop_assert!(answered.is_ok());
        let answered = looked(&mut memory, &mut |view| get_effect_state(view, (this, EffectIndex(count), out)));
        prop_assert!(answered.is_ok());
    }
}
