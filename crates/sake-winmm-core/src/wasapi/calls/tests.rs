//! 音の終端の関数を模型の上で呼ぶ。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, ValueType};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Operation, Step};
use sake_winapi::word::Word;

use super::enumeration::GetDefaultAudioEndpoint;
use super::pending::resumed;
use super::unknown::{AddRef, QueryInterface, Release};
use super::*;

const DATA: u32 = 0x100;

fn memory() -> BTreeMap<u32, u8> {
    (DATA..DATA + 64).map(|at| (at, 0)).collect()
}

pub(super) fn view<'a>(memory: &'a mut BTreeMap<u32, u8>, audio: &'a mut Audio) -> Endpoints<'a> {
    Endpoints { guest: Guest::sole(memory), audio, speakers: true, now: kome::Instant::ZERO }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn prop_the_unknown_counts(extra in 1u32..6, this in 1u32..50) {
        let mut audio = Audio::default();
        let mut memory = memory();
        audio.things.insert(this, Thing::Store);
        for count in 0..extra {
            let step = AddRef::start(view(&mut memory, &mut audio), (ComObject(this),)).expect("held");
            prop_assert!(matches!(step, Step::Done(answer) if answer.value == count.saturating_add(2)));
        }
        let iid = [0u8; 16];
        Guest::sole(&mut memory).write(Va::new(DATA), &iid).expect("mapped");
        let asked = QueryInterface::start(view(&mut memory, &mut audio), (ComObject(this), Va::new(DATA), WordOut::narrow(Va::new(DATA + 32))));
        prop_assert!(asked.is_err());
        for _ in 0..=extra {
            prop_assert!(Release::start(view(&mut memory, &mut audio), (ComObject(this),)).is_ok());
        }
        prop_assert!(thing(&audio, this).is_err());
        // ポインタの出力先は、呼んだプログラムの番地の幅で書く。
        for (width, written) in [(Word::Narrow, 4), (Word::Wide, 8)] {
            Guest::sole(&mut memory).write(Va::new(DATA), &[0xff; 8]).expect("mapped");
            give(&mut Guest::sole(&mut memory), WordOut::field(width, Va::new(DATA)), extra).expect("mapped");
            let bytes = Guest::sole(&mut memory).read::<8>(Va::new(DATA)).expect("mapped");
            let mut expected = [0xff_u8; 8];
            expected[..written].fill(0);
            expected[..4].copy_from_slice(&extra.to_le_bytes());
            prop_assert_eq!(bytes, expected);
        }
    }

    #[test]
    fn prop_things_are_handed_out(speakers: bool, address in 1u32..50) {
        let mut audio = Audio::default();
        let mut memory = memory();
        audio.things.insert(address.saturating_add(100), Thing::Enumerator);
        let mut state = view(&mut memory, &mut audio);
        state.speakers = speakers;
        let step = GetDefaultAudioEndpoint::start(state, (ComObject(address.saturating_add(100)), ValueType(0), ValueType(0), WordOut::narrow(Va::new(DATA)))).expect("enumerator");
        if let Step::Ask(Wanting::Make(Thing::Device(_)), next) = step {
            prop_assert!(speakers);
            prop_assert!(resumed(view(&mut memory, &mut audio), next, address).is_ok());
            prop_assert_eq!(audio.things.value(address), Some(Thing::Device([None; 3])));
        } else {
            prop_assert!(!speakers);
        }
    }
}
