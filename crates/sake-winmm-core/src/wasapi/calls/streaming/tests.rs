//! 流れを読み捨てる方法を模型の上で呼ぶ。

use proptest::prelude::*;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Operation, Step};

use super::super::tests::view;
use super::*;
use crate::wasapi::audio::Audio;
use crate::wasapi::format::{Layout, Sample};
use crate::wasapi::objects::Thing;
use crate::wasapi::stream::Area;

const THIS: u32 = 7;
const OUT: u32 = 0x100;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn prop_the_queries_answer_the_stream(frames in 1u32..1000, again: bool) {
        let mut audio = Audio::default();
        audio.things.insert(THIS, Thing::Client);
        let mut memory = (OUT..OUT + 8).map(|at| (at, 0u8)).collect::<sake_ordered::BTreeMap<_, _>>();
        let asked = GetBufferSize::start(view(&mut memory, &mut audio), (ComObject(THIS), Va::new(OUT))).expect("client");
        let answered = matches!(asked, Step::Done(answer) if answer.value == NOT_INITIALIZED);
        prop_assert!(answered);
        let mut stream = Stream::new(Layout::mixed(Sample::Float), Area { frames, base: 0 });
        stream.refused_again = again;
        audio.streams.insert(THIS, stream);
        GetBufferSize::start(view(&mut memory, &mut audio), (ComObject(THIS), Va::new(OUT))).expect("client");
        prop_assert_eq!(u32::from_le_bytes(Guest::sole(&mut memory).read::<4>(Va::new(OUT)).expect("mapped")), frames);
        let latency = GetStreamLatency::start(view(&mut memory, &mut audio), (ComObject(THIS), Va::new(OUT))).expect("client");
        let expected = if again { DEVICE_INVALIDATED } else { S_OK };
        let matched = matches!(latency, Step::Done(answer) if answer.value == expected);
        prop_assert!(matched);
        let reset = Reset::start(view(&mut memory, &mut audio), (ComObject(THIS),)).expect("client");
        let stopped = matches!(reset, Step::Done(answer) if answer.value == S_OK);
        prop_assert!(stopped);
    }
}
