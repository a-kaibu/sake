//! 入れ物を貸して返す方法を模型の上で呼ぶ。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Operation, Step};

use super::super::tests::view;
use super::*;
use crate::wasapi::audio::Audio;
use crate::wasapi::format::{Layout, Sample};
use crate::wasapi::stream::Area;

const CLIENT: u32 = 7;
const RENDERER: u32 = 8;
const OUT: u32 = 0x100;
const BASE: u32 = 0x200;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn prop_a_lent_buffer_comes_back(wanted in 0u32..12, silent: bool) {
        let mut audio = Audio::default();
        audio.things.insert(CLIENT, Thing::Client);
        audio.things.insert(RENDERER, Thing::Render(CLIENT));
        audio.streams.insert(CLIENT, Stream::new(Layout::mixed(Sample::Float), Area { frames: 8, base: BASE }));
        let mut memory = (OUT..OUT + 4).chain(BASE..BASE + 64).map(|at| (at, 0u8)).collect::<BTreeMap<_, _>>();
        let lent = GetBuffer::start(view(&mut memory, &mut audio), (ComObject(RENDERER), DataLength(wanted), WordOut::narrow(Va::new(OUT)))).expect("renderer");
        let fits = wanted <= 8;
        let answered = matches!(lent, Step::Done(answer) if (answer.value == S_OK) == fits);
        prop_assert!(answered);
        let written = u32::from_le_bytes(Guest::sole(&mut memory).read::<4>(Va::new(OUT)).expect("mapped"));
        prop_assert_eq!(written, if fits && wanted > 0 { BASE } else { 0 });
        let flags = Flags(if silent { SILENT } else { 0 });
        let back = ReleaseBuffer::start(view(&mut memory, &mut audio), (ComObject(RENDERER), DataLength(wanted), flags)).expect("renderer");
        let taken = if fits { S_OK } else { OUT_OF_ORDER };
        let returned = matches!(back, Step::Done(answer) if answer.value == taken);
        prop_assert!(returned);
    }
}
