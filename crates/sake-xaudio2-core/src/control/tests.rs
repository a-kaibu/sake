//! 声を変える方法。

use kome::{Instant, InstanceId, ThreadId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_vector::real::Real;
use sake_winapi::guest::Guest;

use super::effects::{GetParameters, SetParameters, Switch};
use super::mixing::{SetChannelVolumes, SetFilter, SetOutputFilter, SetOutputMatrix, SetVolume};
use super::playing::{Cut, ExitLoop, SetRate, SetRatio, Start, Stop, Submit};
use super::*;
use crate::args::{ByteCount, ChannelCount, EffectIndex, OperationArg, PlayFlags, SampleRate, VoiceRef};
use crate::engine::{Engine, Idling};
use crate::format::{Verdict, Wave};
use crate::quantum::Quantum;
use crate::state::Generation;
use crate::units::{Channels, Rate, Ratio};
use crate::voice::{Kind, Source};

const VOICE: u32 = 100;
const ENGINE: u32 = 1;
const DATA: u32 = 0x100;

fn instance() -> Instance {
    let (stereo, rate) = (Channels::new(2).expect("two"), Rate::new(48_000).expect("rate"));
    let wave = Wave { tag: 1, channels: 2, rate: 48_000, average: 192_000, align: 4, bits: 16, extra: 0, wide: None, adpcm: None };
    let Verdict::Accepted(format) = wave.verdict() else { panic!("16-bit PCM") };
    let mut engine = Engine::new(Quantum::Hundredth, Idling::Ticks);
    engine.add(VoiceId(VOICE), Voice::new(0, stereo, rate, Vec::new(), Kind::Source(Box::new(Source::new(format, Ratio::ONE, None)))), Time(0));
    Instance { refs: 1, unknown: None, engine, service: None, awaited: false, asked: Instant::ZERO, heard: BTreeMap::new(), generation: Generation::Current }
}

fn run<R: Request>(state: &mut (BTreeMap<u32, Instance>, BTreeMap<u32, u8>), args: R::Args) -> Result<Step<Effects, Next>, Halt> {
    let (engines, memory) = state;
    let mut voices = BTreeMap::new();
    voices.insert(VOICE, ENGINE);
    let services = BTreeMap::new();
    let thread = ThreadId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
    let view = Controlling { guest: Guest::sole(memory), engines, voices: &voices, services: &services, now: Time(0), thread };
    Control::<R>::start(view, args)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn prop_requests_answer(flags: u32, set: u32, value: u32, at in DATA..DATA + 16) {
        let mut engines = BTreeMap::new();
        engines.insert(ENGINE, instance());
        let mut state = (engines, (DATA..DATA + 64).map(|at| (at, 0u8)).collect::<BTreeMap<u32, u8>>());
        let (voice, set, at) = (VoiceRef(VOICE), OperationArg(set), Va::new(at));
        let answers = [
            run::<Start>(&mut state, (voice, PlayFlags(flags), set)),
            run::<Stop>(&mut state, (voice, PlayFlags(flags), set)),
            run::<ExitLoop>(&mut state, (voice, set)),
            run::<Cut<false>>(&mut state, (voice,)),
            run::<Cut<true>>(&mut state, (voice,)),
            run::<SetRatio>(&mut state, (voice, Real::from_bits(value), set)),
            run::<SetRate>(&mut state, (voice, SampleRate(value))),
            run::<Submit>(&mut state, (voice, at, Va::new(0))),
            run::<SetFilter>(&mut state, (voice, at, set)),
            run::<SetOutputFilter>(&mut state, (voice, voice, at, set)),
            run::<SetVolume>(&mut state, (voice, Real::from_bits(value), set)),
            run::<SetChannelVolumes>(&mut state, (voice, ChannelCount(2), at, set)),
            run::<SetOutputMatrix>(&mut state, (voice, voice, ChannelCount(2), ChannelCount(2), at, set)),
            run::<Switch<true>>(&mut state, (voice, EffectIndex(value), set)),
            run::<Switch<false>>(&mut state, (voice, EffectIndex(value), set)),
            run::<SetParameters>(&mut state, (voice, EffectIndex(value), at, ByteCount(4), set)),
            run::<GetParameters>(&mut state, (voice, EffectIndex(value), at, ByteCount(4))),
        ];
        for answer in answers {
            prop_assert!(answer.is_ok());
        }
        prop_assert_eq!(operation_set(0), None);
    }
}
