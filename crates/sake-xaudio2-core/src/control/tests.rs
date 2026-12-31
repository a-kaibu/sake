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
use super::objects::Make;
use super::objects::{Create, CreateWithVersion, IID_IUNKNOWN, Object, QueryInterface, fresh, iid_of};
use crate::args::NtdiVersion;
use sake_winapi::args::ComObject;
use super::resting::{Resting, StopEngine as Halting, Unregister};
use super::routing::{SetOutputVoices, sends_at};
use crate::engine::Sender;
use crate::format::Speakers;
use super::engine::{AddRef, Commit, DebugConfiguration, DeviceCount, DeviceDetails, Initialize, Performance, Register, StartEngine, any_owner, owner};
use crate::args::{CreateFlags, DeviceIndex, EngineRef, ListenerRef, Processor};
use crate::args::{ByteCount, ChannelCount, EffectIndex, OperationArg, PlayFlags, SampleRate, VoiceRef};
use crate::engine::{Engine, Idling};
use crate::quantum::Quantum;
use crate::state::Generation;
use crate::units::Channels;
use crate::voice::tests::pcm_source;

const VOICE: u32 = 100;
const ENGINE: u32 = 1;
const DATA: u32 = 0x100;

fn instance() -> Instance {
    let mut engine = Engine::new(Quantum::Hundredth, Idling::Ticks);
    engine.add(VoiceId(VOICE), pcm_source(0), Time(0));
    Instance { refs: 1, unknown: None, engine, service: None, awaited: false, asked: Instant::ZERO, heard: BTreeMap::new(), generation: Generation::Current }
}

fn run<R: Request>(state: &mut (BTreeMap<u32, Instance>, BTreeMap<u32, u8>), args: R::Args) -> Result<Step<Effects, Next>, Halt> {
    let (engines, memory) = state;
    let mut voices = BTreeMap::new();
    voices.insert(VOICE, ENGINE);
    let services = BTreeMap::new();
    let thread = ThreadId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
    let mut unknowns = BTreeMap::new();
    let view = Controlling { guest: Guest::sole(memory), engines, unknowns: &mut unknowns, voices: &voices, services: &services, now: Time(0), thread };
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

    #[test]
    fn prop_engine_requests_answer(listener: u32, set: u32, index in 0u32..3, at in DATA..DATA + 16, null: bool) {
        let mut engines = BTreeMap::new();
        engines.insert(ENGINE, instance());
        let none = BTreeMap::new();
        prop_assert_eq!(owner(&engines, &none, ENGINE).ok(), Some(ENGINE));
        prop_assert!(any_owner(&engines, &none, ENGINE.wrapping_add(1)).is_err());
        let mut state = (engines, (DATA..DATA + 4096).map(|at| (at, 0u8)).collect::<BTreeMap<u32, u8>>());
        let (this, out) = (EngineRef(ENGINE), Va::new(if null { 0 } else { at }));
        let answers = [
            run::<AddRef>(&mut state, (this,)),
            run::<Register>(&mut state, (this, ListenerRef(listener))),
            run::<StartEngine>(&mut state, (this,)),
            run::<Commit>(&mut state, (this, OperationArg(set))),
            run::<Performance>(&mut state, (this, out)),
            run::<DebugConfiguration>(&mut state, (this, out, out)),
            run::<DeviceCount>(&mut state, (this, Va::new(at))),
            run::<DeviceDetails>(&mut state, (this, DeviceIndex(index), Va::new(at))),
            run::<Initialize>(&mut state, (this, CreateFlags(set), Processor(set))),
        ];
        for answer in answers {
            prop_assert!(answer.is_ok() || matches!(answer, Err(Halt::Refused(_))));
        }
    }

    #[test]
    fn prop_output_voices_answer(count in 0u32..4, to: u32, flags in 0u32..3) {
        let mut engines = BTreeMap::new();
        engines.insert(ENGINE, instance());
        let mut memory: BTreeMap<u32, u8> = (DATA..DATA + 64).map(|at| (at, 0)).collect();
        Guest::sole(&mut memory).write_words(Va::new(DATA), &[count, DATA + 8, flags, to]).expect("mapped");
        let sender = Sender { stage: None, channels: Channels::new(2).expect("two"), speakers: Speakers::Usual, fixed: None };
        let engine = &engines.get(&ENGINE).expect("engine").engine;
        let read = sends_at(&mut Guest::sole(&mut memory), engine, Va::new(DATA), sender);
        prop_assert!(read.is_ok() || matches!(read, Err(Halt::Refused(_) | Halt::Fault(_))));
        let mut state = (engines, memory);
        let answer = run::<SetOutputVoices>(&mut state, (VoiceRef(VOICE), Va::new(0)));
        prop_assert!(answer.is_ok() || matches!(answer, Err(Halt::Refused(_))));
    }

    #[test]
    fn prop_resting_waits_only_during_a_pass(listener: u32) {
        let mut engines = BTreeMap::new();
        engines.insert(ENGINE, instance());
        let mut memory: BTreeMap<u32, u8> = BTreeMap::new();
        let (mut unknowns, voices, services) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
        let thread = ThreadId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
        let view = Controlling { guest: Guest::sole(&mut memory), engines: &mut engines, unknowns: &mut unknowns, voices: &voices, services: &services, now: Time(0), thread };
        let stopped = Resting::<Halting>::start(view, (EngineRef(ENGINE),));
        prop_assert!(matches!(stopped, Ok(Step::Done(_))));
        let view = Controlling { guest: Guest::sole(&mut memory), engines: &mut engines, unknowns: &mut unknowns, voices: &voices, services: &services, now: Time(0), thread };
        let removed = Resting::<Unregister>::start(view, (EngineRef(ENGINE), ListenerRef(listener)));
        prop_assert!(matches!(removed, Ok(Step::Done(_))));
    }

    #[test]
    fn prop_objects_are_made_once(flags: u32, legacy: bool) {
        let mut engines = BTreeMap::new();
        let mut held = instance();
        if legacy {
            held.generation = Generation::Legacy { initialized: true };
        }
        engines.insert(ENGINE, held);
        let mut memory: BTreeMap<u32, u8> = (DATA..DATA + 64).map(|at| (at, 0)).collect();
        let generation = if legacy { Generation::Legacy { initialized: true } } else { Generation::Current };
        prop_assert_eq!(fresh(Engine::new(Quantum::Hundredth, Idling::Ticks), generation, Instant::ZERO).refs, 1);
        let iid = if flags.is_multiple_of(2) { IID_IUNKNOWN } else { iid_of(generation) };
        Guest::sole(&mut memory).write(Va::new(DATA), &iid).expect("mapped");
        let (mut unknowns, voices, services) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
        let thread = ThreadId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
        let view = Controlling { guest: Guest::sole(&mut memory), engines: &mut engines, unknowns: &mut unknowns, voices: &voices, services: &services, now: Time(0), thread };
        let asked = QueryInterface::start(view, (ComObject(ENGINE), Va::new(DATA), Va::new(DATA + 32)));
        match asked {
            Ok(Step::Done(_)) => prop_assert!(!flags.is_multiple_of(2)),
            Ok(Step::Ask(Make(object), queried)) => {
                prop_assert_eq!(object, Object::Unknown { legacy });
                let view = Controlling { guest: Guest::sole(&mut memory), engines: &mut engines, unknowns: &mut unknowns, voices: &voices, services: &services, now: Time(0), thread };
                prop_assert!(QueryInterface::resume(view, queried, 9).is_ok());
                prop_assert_eq!(unknowns.get(&9).copied(), Some(ENGINE));
            }
            other => prop_assert!(false, "{other:?}"),
        }
        for version in [false, true] {
            let view = Controlling { guest: Guest::sole(&mut memory), engines: &mut engines, unknowns: &mut unknowns, voices: &voices, services: &services, now: Time(0), thread };
            let out = (Va::new(DATA + 32), CreateFlags(flags), Processor(0));
            let step = if version { CreateWithVersion::start(view, (out.0, out.1, out.2, NtdiVersion(0))) } else { Create::start(view, out) };
            if let Ok(Step::Ask(_, made)) = step {
                let view = Controlling { guest: Guest::sole(&mut memory), engines: &mut engines, unknowns: &mut unknowns, voices: &voices, services: &services, now: Time(0), thread };
                let done = if version { CreateWithVersion::resume(view, made, 10) } else { Create::resume(view, made, 10) };
                prop_assert!(done.is_ok());
            }
        }
    }
}
