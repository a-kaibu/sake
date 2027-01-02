//! 開始・停止と出力の面を模型の上で呼ぶ。

use crate::wasapi::objects::Thing;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Operation, Step};

use super::super::tests::view;
use super::*;
use crate::wasapi::audio::Audio;
use crate::wasapi::format::{Layout, Sample};
use crate::wasapi::objects::IID_RENDER;
use crate::wasapi::stream::{Area, Stream};

const CLIENT: u32 = 7;
const IID: u32 = 0x100;
const OUT: u32 = 0x200;

fn ready() -> (Audio, BTreeMap<u32, u8>) {
    let mut audio = Audio::default();
    audio.things.insert(CLIENT, Thing::Client);
    audio.streams.insert(CLIENT, Stream::new(Layout::mixed(Sample::Float), Area { frames: 8, base: 0 }));
    let memory = (IID..IID + 16).chain(OUT..OUT + 4).map(|at| (at, 0u8)).collect();
    (audio, memory)
}

fn answered(step: Result<Step<Wanting, Pending>, Halt>, expected: u32) -> bool {
    matches!(step, Ok(Step::Done(answer)) if answer.value == expected)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    #[test]
    fn prop_a_stream_starts_and_stops_once(evented: bool) {
        let (mut audio, mut memory) = ready();
        audio.streams.get_mut(&CLIENT).expect("set up").evented = evented;
        let first = if evented { HANDLE_NOT_SET } else { S_OK };
        prop_assert!(answered(Start::start(view(&mut memory, &mut audio), (ComObject(CLIENT),)), first));
        let second = if evented { HANDLE_NOT_SET } else { NOT_STOPPED };
        prop_assert!(answered(Start::start(view(&mut memory, &mut audio), (ComObject(CLIENT),)), second));
        let stopped = if evented { S_FALSE } else { S_OK };
        prop_assert!(answered(Stop::start(view(&mut memory, &mut audio), (ComObject(CLIENT),)), stopped));
        prop_assert!(answered(Stop::start(view(&mut memory, &mut audio), (ComObject(CLIENT),)), S_FALSE));
    }

    #[test]
    fn prop_the_render_service_is_one_object(render in 1u32..1000) {
        let (mut audio, mut memory) = ready();
        Guest::sole(&mut memory).write(Va::new(IID), &IID_RENDER).expect("mapped");
        let arguments = (ComObject(CLIENT), Va::new(IID), WordOut::narrow(Va::new(OUT)));
        let step = GetService::start(view(&mut memory, &mut audio), arguments).expect("client");
        let Step::Ask(Wanting::Make(Thing::Render(CLIENT)), next) = step else { return Err(TestCaseError::fail("not made")) };
        let at = render.saturating_add(100);
        prop_assert!(answered(resumed(view(&mut memory, &mut audio), next, at), S_OK));
        prop_assert!(answered(GetService::start(view(&mut memory, &mut audio), arguments), S_OK));
        prop_assert_eq!(audio.streams.get(&CLIENT).and_then(|stream| stream.render), Some(at));
    }
}
