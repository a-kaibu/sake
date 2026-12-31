//! 知らせのイベントの設定を模型の上で呼ぶ。

use proptest::prelude::*;
use sake_kernel32_core::handles::Handles;
use sake_winapi::args::{ComObject, Handle};
use sake_winapi::step::{Operation, Step};

use super::*;
use crate::wasapi::format::{Layout, Sample};
use crate::wasapi::stream::{Area, Stream};

const CLIENT: u32 = 7;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    #[test]
    fn prop_a_missing_event_is_refused_by_kind(evented: bool, handle in 1u32..100) {
        let mut audio = Audio::default();
        audio.things.insert(CLIENT, Thing::Client);
        let handles = Handles::default();
        let start = |audio: &Audio, handle| SetEventHandle::start(Listening { audio, handles: &handles }, (ComObject(CLIENT), Handle(handle)));
        let answered = |step: Result<Step<Wanting, Pending>, Halt>, expected| matches!(step, Ok(Step::Done(answer)) if answer.value == expected);
        prop_assert!(answered(start(&audio, 0), E_INVALIDARG));
        prop_assert!(start(&audio, handle).is_err());
        let mut stream = Stream::new(Layout::mixed(Sample::Float), Area { frames: 8, base: 0 });
        stream.evented = evented;
        audio.streams.insert(CLIENT, stream);
        let step = start(&audio, handle);
        if evented {
            prop_assert!(answered(step, E_HANDLE));
        } else {
            prop_assert!(step.is_err());
        }
    }
}
