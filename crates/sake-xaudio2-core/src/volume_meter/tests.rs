use proptest::prelude::*;

use kome::ProcessId;
use sake_ordered::BTreeMap;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{ComObject, Param};
use sake_winapi::guest::{Guest, Memory, Va};
use sake_winapi::step::{Halt, Operation, Step};

use super::objects::{Create, Face, IID_IXAPOPARAMETERS, Release, Wanting, add_ref, query_interface};
use super::{
    Calls, Faces, FormatSupport, Handing, Meters, Registration, S_OK, UNSUPPORTED_FORMAT, calc_frames, get_parameters, ignore_settings, lock_for_process,
    process, reset, unlock_for_process,
};
/// WAVE_FORMAT_IEEE_FLOAT。
const IEEE_FLOAT: u16 = 3;
use crate::meter::registration;

/// 書いていない番地は 0 と読む、番地ごとのバイト。
#[derive(Default)]
struct Sparse(BTreeMap<u32, u8>);

impl Sparse {
    fn put(&mut self, at: u32, bytes: &[u8]) {
        self.0.extend((at..).zip(bytes.iter().copied()));
    }

    fn words(&mut self, at: u32, words: &[u32]) {
        for (index, word) in (0_u32..).zip(words) {
            self.put(at.saturating_add(index.saturating_mul(4)), &word.to_le_bytes());
        }
    }

    fn get(&self, at: u32, len: usize) -> Vec<u8> {
        (at..).take(len).map(|address| self.0.get(&address).copied().unwrap_or_default()).collect()
    }
}

impl Memory for Sparse {
    fn load(&mut self, _: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        into.copy_from_slice(&self.get(at.get(), into.len()));
        Ok(())
    }

    fn store(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        for (offset, &byte) in bytes.iter().enumerate() {
            let address = at.get().saturating_add(u32::try_from(offset).unwrap());
            self.0.insert(address, byte);
        }
        Ok(())
    }

    fn writable(&mut self, _: ProcessId, _: Va, _: usize) -> Result<(), Halt> {
        Ok(())
    }
}

const OBJECT: u32 = 0x10;
const PARAMETERS: u32 = 0x20;
const INPUT: u32 = 0x100;
const OUTPUT: u32 = 0x200;
const FORMAT: u32 = 0x300;
const SAMPLES: u32 = 0x400;
const OUT: u32 = 0x500;
const BLOCK: u32 = 0x1000;

fn calls<'a>(memory: &'a mut Sparse, meters: &'a mut Meters) -> Calls<'a> {
    Calls { guest: Guest::sole(memory), meters }
}

fn made() -> (Sparse, Meters) {
    let mut meters = Meters::default();
    meters.insert(Faces { meter: OBJECT, parameters: PARAMETERS });
    (Sparse::default(), meters)
}

/// 単精度の WAVEFORMATEX を `at` に置く。
fn format(memory: &mut Sparse, at: u32, channels: u16, rate: u32) {
    let mut bytes = Vec::new();
    bytes.extend(IEEE_FLOAT.to_le_bytes());
    bytes.extend(channels.to_le_bytes());
    bytes.extend(rate.to_le_bytes());
    bytes.extend([0; 6]);
    bytes.extend(32_u16.to_le_bytes());
    memory.put(at, &bytes);
}

/// ブロックの頼みに [`BLOCK`] を渡して最後まで進め、戻り値を返す。
fn run<O>(memory: &mut Sparse, meters: &mut Meters, args: O::Args) -> u32
where
    O: for<'a> Operation<State<'a> = Calls<'a>, Ask = Allocate>,
{
    let mut step = O::start(calls(memory, meters), args).unwrap();
    loop {
        match step {
            Step::Done(answer) => return answer.value,
            Step::Ask(_, next) => step = O::resume(calls(memory, meters), next, Some(vec![BLOCK])).unwrap(),
        }
    }
}

/// `channels` チャンネルで lock する。
fn lock(memory: &mut Sparse, meters: &mut Meters, channels: u16) -> u32 {
    format(memory, FORMAT, channels, 48_000);
    memory.words(INPUT, &[FORMAT, 64]);
    let args = (ComObject(OBJECT), Param(1), Va::new(INPUT), Param(1), Va::new(INPUT));
    lock_for_process(calls(memory, meters), args).unwrap().value
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn prop_both_faces_find_the_meter(object in 1..1000_u32, parameters in 1000..2000_u32) {
        let mut meters = Meters::default();
        meters.insert(Faces { meter: object, parameters });
        prop_assert!(meters.contains(object));
        prop_assert_eq!(meters.owner(parameters), Ok(object));
        prop_assert_eq!(meters.owner(object), Ok(object));
        prop_assert_eq!(meters.remove(object), Some(parameters));
        prop_assert!(meters.owner(object).is_err() && meters.owner(parameters).is_err());
    }

    #[test]
    fn prop_methods_answer_for_both_faces(frames: u32, face in prop::sample::select(vec![OBJECT, PARAMETERS])) {
        let (mut memory, mut meters) = made();
        let this = ComObject(face);
        prop_assert_eq!(ignore_settings(calls(&mut memory, &mut meters), (this, Va::new(0), Param(0))).map(|answer| answer.value), Ok(S_OK));
        prop_assert_eq!(reset(calls(&mut memory, &mut meters), (this,)).map(|answer| answer.value), Ok(S_OK));
        prop_assert_eq!(unlock_for_process(calls(&mut memory, &mut meters), (this,)).map(|answer| answer.value), Ok(S_OK));
        prop_assert_eq!(calc_frames(calls(&mut memory, &mut meters), (this, Param(frames))).map(|answer| answer.value), Ok(frames));
        prop_assert!(calc_frames(calls(&mut memory, &mut meters), (ComObject(0), Param(frames))).is_err());
    }

    #[test]
    fn prop_lock_takes_only_matching_formats(channels in 1..8_u16, other in 1..8_u16) {
        let (mut memory, mut meters) = made();
        format(&mut memory, FORMAT, channels, 48_000);
        format(&mut memory, OUT, other, 48_000);
        memory.words(INPUT, &[FORMAT, 64]);
        memory.words(OUTPUT, &[OUT, 64]);
        let args = (ComObject(OBJECT), Param(1), Va::new(INPUT), Param(1), Va::new(OUTPUT));
        let value = lock_for_process(calls(&mut memory, &mut meters), args).map(|answer| answer.value);
        prop_assert_eq!(value, Ok(if channels == other { S_OK } else { UNSUPPORTED_FORMAT }));
    }

    #[test]
    fn prop_process_passes_the_flags_on(channels in 1..4_u16, frames in 1..16_u32, sample in 0..0x3F80_0000_u32) {
        let (mut memory, mut meters) = made();
        prop_assert_eq!(lock(&mut memory, &mut meters, channels), S_OK);
        let count = frames.saturating_mul(u32::from(channels));
        memory.words(SAMPLES, &vec![sample; usize::try_from(count).unwrap()]);
        memory.words(INPUT, &[SAMPLES, 1, frames]);
        let args = (ComObject(OBJECT), Param(1), Va::new(INPUT), Param(1), Va::new(OUTPUT), Param(1));
        prop_assert_eq!(process(calls(&mut memory, &mut meters), args).map(|answer| answer.value), Ok(S_OK));
        prop_assert_eq!(memory.get(OUTPUT.saturating_add(4), 8), memory.get(INPUT.saturating_add(4), 8));
        memory.words(OUT, &[OUTPUT, 0, u32::from(channels)]);
        let args = (ComObject(PARAMETERS), Va::new(OUT), Param(12));
        prop_assert_eq!(get_parameters(calls(&mut memory, &mut meters), args).map(|answer| answer.value), Ok(S_OK));
        for channel in 0..u32::from(channels) {
            prop_assert_eq!(memory.get(OUTPUT.saturating_add(channel.saturating_mul(4)), 4), sample.to_le_bytes().to_vec());
        }
    }

    #[test]
    fn prop_registration_is_written_to_a_new_block(face in prop::sample::select(vec![OBJECT, PARAMETERS])) {
        let (mut memory, mut meters) = made();
        prop_assert_eq!(run::<Handing<Registration>>(&mut memory, &mut meters, (ComObject(face), Va::new(OUT))), S_OK);
        prop_assert_eq!(memory.get(OUT, 4), BLOCK.to_le_bytes().to_vec());
        prop_assert_eq!(memory.get(BLOCK, registration().len()), registration());
    }

    #[test]
    fn prop_formats_are_offered_the_nearest(channels in 1..8_u16, rate in prop::sample::select(vec![44_100_u32, 48_000])) {
        let (mut memory, mut meters) = made();
        format(&mut memory, FORMAT, channels, rate);
        format(&mut memory, INPUT, 2, 48_000);
        let args = (ComObject(OBJECT), Va::new(INPUT), Va::new(FORMAT), Va::new(OUT));
        let value = run::<Handing<FormatSupport>>(&mut memory, &mut meters, args);
        let same = channels == 2 && rate == 48_000;
        prop_assert_eq!(value, if same { S_OK } else { UNSUPPORTED_FORMAT });
        prop_assert_eq!(memory.get(OUT, 4), if same { vec![0; 4] } else { BLOCK.to_le_bytes().to_vec() });
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn prop_both_faces_answer_queries(through_parameters: bool, extra in 1u32..4) {
        let (mut memory, mut meters) = made();
        let this = ComObject(if through_parameters { PARAMETERS } else { OBJECT });
        memory.put(FORMAT, &IID_IXAPOPARAMETERS);
        let answer = query_interface(calls(&mut memory, &mut meters), (this, Va::new(FORMAT), Va::new(OUT))).unwrap();
        prop_assert_eq!(answer.value, S_OK);
        prop_assert_eq!(memory.get(OUT, 4), PARAMETERS.to_le_bytes().to_vec());
        for count in 0..extra {
            prop_assert_eq!(add_ref(calls(&mut memory, &mut meters), (this,)).unwrap().value, count.saturating_add(3));
        }
        for left in (0..extra.saturating_add(2)).rev() {
            let step = Release::start(calls(&mut memory, &mut meters), (this,)).unwrap();
            if left == 0 {
                let freed = matches!(step, Step::Ask(Wanting::Free(Faces { meter: OBJECT, parameters: PARAMETERS }), _));
                prop_assert!(freed);
            } else {
                let counted = matches!(step, Step::Done(answer) if answer.value == left);
                prop_assert!(counted);
            }
        }
        prop_assert!(!meters.contains(OBJECT));
    }

    #[test]
    fn prop_a_meter_is_made_of_two_faces(first in 1u32..100) {
        let mut memory = Sparse::default();
        let mut meters = Meters::default();
        let step = Create::start(calls(&mut memory, &mut meters), (Va::new(OUT),)).unwrap();
        let Step::Ask(Wanting::Make(Face::Meter), next) = step else { return Err(TestCaseError::fail("no meter")) };
        let step = Create::resume(calls(&mut memory, &mut meters), next, first).unwrap();
        let Step::Ask(Wanting::Make(Face::Parameters), next) = step else { return Err(TestCaseError::fail("no parameters")) };
        let step = Create::resume(calls(&mut memory, &mut meters), next, first.saturating_add(100)).unwrap();
        let done = matches!(step, Step::Done(answer) if answer.value == S_OK);
        prop_assert!(done);
        prop_assert!(meters.contains(first));
        prop_assert_eq!(memory.get(OUT, 4), first.to_le_bytes().to_vec());
    }
}
