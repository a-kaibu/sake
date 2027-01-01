//! 声を作る方法の引数の確かめ。

use kome::{Instant, InstanceId, ThreadId};
use proptest::prelude::*;
use sake_vector::real::Real;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;

use super::*;
use crate::engine::{Engine, Idling, Time};
use crate::voice::VoiceId;
use crate::quantum::Quantum;

const ENGINE: u32 = 1;
const WAVE: u32 = 0x100;
const OUT: u32 = 0x200;

/// 2 チャンネル 44100 Hz の 16 ビット PCM の WAVEFORMATEX を持つメモリ。
fn memory(channels: u16) -> BTreeMap<u32, u8> {
    let align = channels.saturating_mul(2);
    let bytes: Vec<u8> = [1u16.to_le_bytes(), channels.to_le_bytes()]
        .concat()
        .into_iter()
        .chain(44_100u32.to_le_bytes())
        .chain(44_100u32.saturating_mul(u32::from(align)).to_le_bytes())
        .chain([align.to_le_bytes(), 16u16.to_le_bytes(), 0u16.to_le_bytes()].concat())
        .collect();
    (WAVE..).zip(bytes).collect()
}

fn run((generation, mastered): (Generation, bool), memory: &mut BTreeMap<u32, u8>, plan: impl FnOnce(Controlling<'_>) -> Result<Plan, Halt>) -> Result<Plan, Halt> {
    let mut engine = Engine::new(Quantum::Hundredth, Idling::Ticks);
    if let Some((channels, rate)) = Channels::new(2).zip(Rate::new(48_000)).filter(|_| mastered) {
        engine.add(VoiceId(WAVE), Voice::new(0, channels, rate, Vec::new(), Kind::Master), Time(0));
    }
    let mut engines = BTreeMap::new();
    engines.insert(ENGINE, Instance { refs: 1, unknown: None, engine, service: None, awaited: false, asked: Instant::ZERO, heard: BTreeMap::new(), generation });
    let (mut unknowns, voices, services) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    let thread = ThreadId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
    plan(Controlling { guest: Guest::sole(memory), engines: &mut engines, unknowns: &mut unknowns, voices: &voices, services: &services, now: Time(0), thread })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn prop_source_voices_are_planned(flags in 0u32..16, channels in 1u16..3, out in prop_oneof![Just(0u32), Just(OUT)]) {
        let args = (EngineRef(ENGINE), Va::new(out), Va::new(WAVE), VoiceFlags(flags), Real::from_bits(2.0f32.to_bits()), VoiceCallbackRef(0), Va::new(0), Va::new(0));
        let plan = run((Generation::Current, true), &mut memory(channels), |calls| source(calls, args));
        // 周波数を変えない声 (44100 Hz) は、48000 Hz の主の声へは送れない。
        let taken = out != 0 && flags & !(NO_PITCH | NO_SRC | USE_FILTER) == 0 && flags & NO_SRC == 0;
        prop_assert_eq!(matches!(plan, Ok(Plan::Make(_))), taken);
        prop_assert_eq!(matches!(plan, Ok(Plan::Answer(REFUSED))), !taken);
    }

    #[test]
    fn prop_mixing_voices_are_planned(channels in 0u32..3, rate in prop_oneof![Just(0u32), Just(48_000u32)], flags in 0u32..2) {
        let (engine, out, none) = (EngineRef(ENGINE), Va::new(OUT), Va::new(0));
        let (count, hertz) = (ChannelCount(channels), SampleRate(rate));
        let args = (engine, out, count, hertz, VoiceFlags(flags), ProcessingStage(0), none, none);
        let mixed = run((Generation::Current, true), &mut BTreeMap::new(), |calls| submix(calls, args));
        prop_assert_eq!(matches!(mixed, Ok(Plan::Make(_))), channels != 0 && rate != 0 && flags == 0);
        let args = (EngineRef(ENGINE), out, ChannelCount(channels), SampleRate(rate), VoiceFlags(flags), none, none, StreamCategory(0));
        let main = run((Generation::Current, false), &mut BTreeMap::new(), |calls| mastering(calls, args));
        prop_assert_eq!(matches!(main, Ok(Plan::Make(_))), flags == 0);
        let args = (EngineRef(ENGINE), out, ChannelCount(channels), SampleRate(rate), VoiceFlags(flags), DeviceIndex(0), none);
        let legacy = run((Generation::Legacy { initialized: true }, false), &mut BTreeMap::new(), |calls| mastering_legacy(calls, args));
        prop_assert_eq!(matches!(legacy, Ok(Plan::Make(_))), flags == 0);
        prop_assert_eq!(legacy.is_err(), flags != 0);
    }
}
