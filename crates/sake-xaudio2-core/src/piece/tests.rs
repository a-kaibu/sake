//! 一拍の作業場。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;

use super::*;
use crate::effects::Object;
use crate::engine::{Idling, Time};
use crate::quantum::Quantum;
use crate::voice::VoiceId;
use crate::voice::tests::pcm_source;

const DATA: u32 = 0x100;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn prop_a_piece_is_written_and_read(samples in prop::collection::vec(-1.0f32..1.0, 0..16), silent: bool, enabled: bool) {
        let mut engine = Engine::new(Quantum::Hundredth, Idling::Ticks);
        engine.add(VoiceId(5), pcm_source(0), Time(0));
        let channels = pcm_source(0).channels();
        let object = Object(core::num::NonZeroU32::MIN);
        let job = Job { voice: VoiceId(5), at: 0, effect: object, parameters: None, enabled, silent, samples: samples.clone() };
        let frames = frames_of(&engine, &job).expect("voice");
        prop_assert_eq!(frames, frames_in(samples.len(), channels));
        prop_assert!(size_of(&job) >= SAMPLES_AT);
        let mut memory: BTreeMap<u32, u8> = (DATA..DATA + 256).map(|at| (at, 0)).collect();
        let args = write(Guest::sole(&mut memory), Block(DATA), &job, frames).expect("mapped");
        prop_assert_eq!(args, [1, DATA, 1, DATA + PIECE_OUT, u32::from(enabled)]);
        let (read_frames, was_silent, back) = read(Guest::sole(&mut memory), Block(DATA), samples.len()).expect("mapped");
        prop_assert_eq!((read_frames, was_silent), (frames, silent));
        prop_assert_eq!(back, if silent { vec![0.0; samples.len()] } else { samples });
    }
}
