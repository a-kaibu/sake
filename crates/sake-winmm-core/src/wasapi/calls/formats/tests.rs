//! 形式と周期の問い合わせを模型の上で呼ぶ。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, ValueType};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Operation, Step};
use sake_winapi::word::Word;

use super::super::tests::view;
use super::*;
use crate::wasapi::audio::Audio;

const THIS: u32 = 7;
const FORMAT: u32 = 0x100;
const OUT: u32 = 0x200;

fn memory() -> BTreeMap<u32, u8> {
    (FORMAT..FORMAT + 64).chain(OUT..OUT + 16).map(|at| (at, 0)).collect()
}

fn client_audio() -> Audio {
    let mut audio = Audio::default();
    audio.things.insert(THIS, Thing::Client);
    audio
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn prop_the_formats_are_judged(mode in 0u32..3, channels in 1u16..4) {
        let mut audio = client_audio();
        let mut memory = memory();
        let mut bytes = mix();
        bytes[2..4].copy_from_slice(&channels.to_le_bytes());
        Guest::sole(&mut memory).write(Va::new(FORMAT), &bytes).expect("mapped");
        let read = read_format(&mut Guest::sole(&mut memory), Va::new(FORMAT));
        let step = IsFormatSupported::start(view(&mut memory, &mut audio), (ComObject(THIS), ValueType(mode), Va::new(FORMAT), WordOut::narrow(Va::new(OUT))));
        match mode {
            EXCLUSIVE => prop_assert!(step.is_err()),
            SHARED => prop_assert_eq!(step.is_ok(), read.is_ok()),
            _ => {
                let rejected = matches!(step, Ok(Step::Done(answer)) if answer.value == UNSUPPORTED_FORMAT);
                prop_assert!(rejected);
            }
        }
    }

    #[test]
    fn prop_the_mix_is_first_once(address in 1u32..1000) {
        let mut audio = client_audio();
        let mut memory = memory();
        for first in [true, false] {
            let step = GetMixFormat::start(view(&mut memory, &mut audio), (ComObject(THIS), WordOut::narrow(Va::new(OUT)))).expect("client");
            let Step::Ask(Wanting::Block { bytes, of: Block::Mix }, next) = step else { return Err(TestCaseError::fail("no block")) };
            prop_assert_eq!(bytes, mix());
            let step = resumed(view(&mut memory, &mut audio), next, address).expect("written");
            let cleared = matches!(step, Step::Done(answer) if answer.error.is_some());
            prop_assert_eq!(cleared, first);
        }
    }

    #[test]
    fn prop_the_period_fills_the_asked_outputs(usual: bool, least: bool) {
        let mut audio = client_audio();
        let mut memory = memory();
        let at = |asked: bool, offset: u32| Va::new(if asked { OUT.saturating_add(offset) } else { 0 });
        let step = GetDevicePeriod::start(view(&mut memory, &mut audio), (ComObject(THIS), at(usual, 0), at(least, 8))).expect("client");
        let answered = matches!(step, Step::Done(answer) if (answer.value == S_OK) == (usual || least));
        prop_assert!(answered);
        let word = u64::from_le_bytes(Guest::sole(&mut memory).read::<8>(Va::new(OUT)).expect("mapped"));
        prop_assert_eq!(word, if usual { PERIOD } else { 0 });
    }
}

/// 欄の食い違う形式への答えは、番地の幅で違う。
#[test]
fn a_broken_format_is_answered_by_width() {
    for (width, answer) in [(Word::Narrow, 0x8007_0057_u32), (Word::Wide, 0x8889_0008)] {
        let mut audio = client_audio();
        let mut memory = memory();
        let mut bytes = mix();
        // nBlockAlign を食い違わせる。
        bytes[12] = bytes[12].wrapping_add(1);
        Guest::sole(&mut memory).write(Va::new(FORMAT), &bytes).expect("mapped");
        let closest = WordOut::field(width, Va::new(OUT));
        let step = IsFormatSupported::start(view(&mut memory, &mut audio), (ComObject(THIS), ValueType(SHARED), Va::new(FORMAT), closest));
        assert!(matches!(step, Ok(Step::Done(answered)) if answered.value == answer));
    }
}
