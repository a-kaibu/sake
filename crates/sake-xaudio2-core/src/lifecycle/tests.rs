//! 声を作って片付ける流れ。

use core::num::NonZeroU32;

use kome::{InstanceId, ObjectId, ThreadId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;

use super::*;
use crate::args::{ChannelCount, EngineRef, ProcessingStage, SampleRate, StreamCategory, VoiceFlags, VoiceRef};
use crate::control::objects::fresh;
use crate::engine::{Engine, Idling};
use crate::quantum::Quantum;
use crate::state::Generation;

const ENGINE: u32 = 1;
const OUT: u32 = 0x200;

/// 止まった訳を、試験の失敗にする。
fn failed(halt: Halt) -> TestCaseError {
    TestCaseError::fail(format!("{halt:?}"))
}

/// 頼みに返事をしながら最後まで進め、返した語と、行った返事の無い頼みを返す。
fn run<B: Begin>(audio: &mut Xaudio2, memory: &mut BTreeMap<u32, u8>, args: B::Args) -> Result<(u32, Vec<Deed>), TestCaseError> {
    let thread = ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    let mut deeds = Vec::new();
    let mut step = Life::<B>::start(Living { guest: Guest::sole(memory), audio, now: Time(0), thread }, args).map_err(failed)?;
    loop {
        let (want, next) = match step {
            Step::Done(answer) => return Ok((answer.value, deeds)),
            Step::Ask(want, next) => (want, next),
        };
        let living_voices = audio.voices.len();
        let got = match want {
            Want::Make { .. } => {
                // 番地は主の声が 0x100、次が 0x104。
                Got::Made(u32::try_from(living_voices).unwrap_or_default().saturating_mul(4).saturating_add(0x100))
            }
            Want::Start { before, .. } => {
                deeds.extend(before);
                let signal = ObjectId::saved(7, NonZeroU32::MIN, InstanceId::new(1));
                Got::Started { thread: ThreadId::saved(2, NonZeroU32::MIN, InstanceId::new(1)), wake: signal, rested: signal }
            }
            Want::Deeds(done) => {
                deeds.extend(done);
                Got::Done
            }
            Want::Rest(_) | Want::Scratch(_) | Want::Invoke(_) => return Err(TestCaseError::fail("拍も効果も無いのに頼んだ")),
        };
        step = Life::<B>::resume(Living { guest: Guest::sole(memory), audio, now: Time(0), thread }, next, got).map_err(failed)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn prop_voices_live_and_die_with_their_engine(extra in 0u32..3) {
        let mut audio = Xaudio2::default();
        let mut memory = (OUT..OUT + 4).map(|at| (at, 0u8)).collect::<BTreeMap<u32, u8>>();
        let mut instance = fresh(Engine::new(Quantum::Hundredth, Idling::Ticks), Generation::Current, kome::Instant::ZERO);
        instance.refs = extra.saturating_add(1);
        audio.engines.insert(ENGINE, instance);
        let (engine, out, none) = (EngineRef(ENGINE), Va::new(OUT), Va::new(0));
        let (answer, deeds) = run::<CreateMastering>(&mut audio, &mut memory, (engine, out, ChannelCount(0), SampleRate(0), VoiceFlags(0), none, none, StreamCategory(0)))?;
        prop_assert_eq!(answer, 0);
        prop_assert!(deeds.contains(&Deed::Sharpen));
        let args = (EngineRef(ENGINE), out, ChannelCount(1), SampleRate(48_000), VoiceFlags(0), ProcessingStage(0), none, none);
        prop_assert_eq!(run::<CreateSubmix>(&mut audio, &mut memory, args)?.0, 0);
        let [master, submix] = [0x100u32, 0x104u32];
        // 混ぜる声は送る声が無いので壊せ、主の声は混ぜる声が送るので残る。
        prop_assert_eq!(run::<DestroyVoice>(&mut audio, &mut memory, (VoiceRef(master),))?, (0, Vec::new()));
        prop_assert_eq!(run::<DestroyVoice>(&mut audio, &mut memory, (VoiceRef(submix),))?.1, vec![Deed::Free(submix)]);
        for left in (1..=extra).rev() {
            prop_assert_eq!(run::<Release>(&mut audio, &mut memory, (ComObject(ENGINE),))?.0, left);
        }
        let (answer, deeds) = run::<Release>(&mut audio, &mut memory, (ComObject(ENGINE),))?;
        prop_assert_eq!(answer, 0);
        prop_assert!(deeds.contains(&Deed::Free(ENGINE)) && deeds.contains(&Deed::Relax));
        prop_assert!(audio.engines.is_empty() && audio.voices.is_empty());
    }
}
