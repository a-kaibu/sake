use proptest::prelude::*;

use sake_winapi::args::{DataLength, DeviceNumber, Flags, Mixer};
use sake_winapi::portable::{HandleOut, MixerControlsAt, MixerDetailsAt, MixerLineAt, SizeT};
use sake_winapi::word::Word;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};

use super::table::{CONTROL_ID_AT, CONTROL_TYPE_AT, LINE_ID_AT, MIXER_LINES, caps_bytes};
use super::{CONTROL_VOLUME, Identity, Mixers, Mixing, mixer_close, mixer_get_id, mixer_get_control_details_a, mixer_get_dev_caps_a, mixer_get_line_controls_a, mixer_get_line_info_a, mixer_get_line_info_w, mixer_get_num_devs, mixer_open, mixer_set_control_details};
use super::layout::sizes;
use crate::testing::Window;

const OUT: u32 = Window::BASE;

fn view<'a>(memory: &'a mut Window, mixers: &'a mut Mixers, loudest: u16) -> Mixing<'a> {
    Mixing { guest: Guest::sole(memory), mixers, speakers: true, loudest }
}

fn open(memory: &mut Window, mixers: &mut Mixers, window: u32) -> u32 {
    let flags = if window == 0 { 0 } else { 0x0001_0000 };
    let args = (HandleOut::narrow(Va::new(OUT)), DeviceNumber(0), SizeT(u64::from(window)), SizeT(0), Flags(flags));
    assert_eq!(mixer_open(view(memory, mixers, 0), args).map(|answer| answer.value), Ok(0));
    let mut bytes = [0; 4];
    Guest::sole(memory).read_into(Va::new(OUT), &mut bytes).unwrap();
    u32::from_le_bytes(bytes)
}

/// MIXERCONTROLDETAILS (値は `values` に) を `OUT` に置く。
fn details(memory: &mut Window, control: u32, value: u32) -> MixerDetailsAt {
    let values = OUT.saturating_add(24);
    let words = [24, control, 1, 0, 4, values, value];
    let bytes: Vec<u8> = words.iter().flat_map(|word: &u32| word.to_le_bytes()).collect();
    Guest::sole(memory).write(Va::new(OUT), &bytes).unwrap();
    MixerDetailsAt::narrow(Va::new(OUT))
}

fn volume_controls() -> Vec<u32> {
    let controls = MIXER_LINES.iter().flat_map(|line| line.controls);
    controls.filter(|control| control.words[CONTROL_TYPE_AT] == CONTROL_VOLUME).map(|control| control.words[CONTROL_ID_AT]).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn prop_only_a_window_mixer_notifies(windows in prop::collection::vec(0..3_u32, 1..6)) {
        let (mut memory, mut mixers) = (Window::default(), Mixers::default());
        let handles: Vec<u32> = windows.iter().map(|window| open(&mut memory, &mut mixers, *window)).collect();
        prop_assert_eq!(mixers.notifies(), windows.iter().any(|window| *window != 0));
        for handle in handles {
            let closed = mixer_close(view(&mut memory, &mut mixers, 0), (Mixer(handle),)).map(|answer| answer.value);
            prop_assert_eq!(closed, Ok(0));
            let again = mixer_close(view(&mut memory, &mut mixers, 0), (Mixer(handle),)).map(|answer| answer.value);
            prop_assert_eq!(again, Ok(5));
        }
        prop_assert!(!mixers.notifies());
    }

    #[test]
    fn prop_the_first_count_and_open_clear_the_error(calls in 1..5_u32) {
        let (mut memory, mut mixers) = (Window::default(), Mixers::default());
        for call in 0..calls {
            let count = mixer_get_num_devs(view(&mut memory, &mut mixers, 0), ()).unwrap();
            prop_assert_eq!(count.error, (call == 0).then_some(WinError::SUCCESS));
            let args = (HandleOut::narrow(Va::new(OUT)), DeviceNumber(0), SizeT(0), SizeT(0), Flags(0));
            let opened = mixer_open(view(&mut memory, &mut mixers, 0), args).unwrap();
            prop_assert_eq!(opened.error, (call == 0).then_some(WinError::SUCCESS));
        }
    }

    #[test]
    fn prop_caps_are_cut_to_the_asked_size(size in prop_oneof![Just(4_u32), Just(48_u32)]) {
        let (mut memory, mut mixers) = (Window::default(), Mixers::default());
        let args = (SizeT(0), Va::new(OUT), DataLength(size));
        prop_assert_eq!(mixer_get_dev_caps_a(view(&mut memory, &mut mixers, 0), args).map(|answer| answer.value), Ok(0));
        let want: Vec<u8> = caps_bytes().into_iter().zip(0..size).map(|(byte, _)| byte).collect();
        prop_assert_eq!(memory.written(), want);
    }

    #[test]
    fn prop_volume_controls_tell_the_loudest(loudest: u16, value: u32) {
        let (mut memory, mut mixers) = (Window::default(), Mixers::default());
        for control in volume_controls() {
            let at = details(&mut memory, control, value);
            let told = mixer_get_control_details_a(view(&mut memory, &mut mixers, loudest), (Mixer(0), at, Flags(0)));
            prop_assert_eq!(told.map(|answer| answer.value), Ok(0));
            prop_assert_eq!(Guest::sole(&mut memory).words::<1>(Va::new(OUT.saturating_add(24))), Ok([u32::from(loudest)]));
            let at = details(&mut memory, control, value);
            let level = mixer_set_control_details(view(&mut memory, &mut mixers, loudest), (Mixer(0), at, Flags(0)));
            prop_assert_eq!(level, Ok(u16::try_from(value).ok()));
        }
    }

    #[test]
    fn prop_a_line_is_found_by_its_id(id in prop_oneof![prop::sample::select(MIXER_LINES.iter().map(|line| line.words[LINE_ID_AT]).collect::<Vec<_>>()), any::<u32>()]) {
        let (mut memory, mut mixers) = (Window::default(), Mixers::default());
        let handle = open(&mut memory, &mut mixers, 0);
        let bytes: Vec<u8> = [168, 0, 0, id].iter().flat_map(|word: &u32| word.to_le_bytes()).collect();
        Guest::sole(&mut memory).write(Va::new(OUT), &bytes).unwrap();
        let answer = mixer_get_line_info_a(view(&mut memory, &mut mixers, 0), (Mixer(handle), MixerLineAt::narrow(Va::new(OUT)), Flags(2)));
        if let Some(line) = MIXER_LINES.iter().find(|line| line.words[LINE_ID_AT] == id) {
            prop_assert_eq!(answer.map(|answer| answer.value), Ok(0));
            prop_assert_eq!(Guest::sole(&mut memory).words::<10>(Va::new(OUT)), Ok(line.words));
        } else {
            prop_assert_eq!(answer.map(|answer| answer.value), Ok(0x400));
        }
    }

    #[test]
    fn prop_a_wide_line_shifts_past_the_user_value(line in prop::sample::select((0..MIXER_LINES.len()).collect::<Vec<_>>())) {
        let line = &MIXER_LINES[line];
        for chars in [Encoding::Ansi, Encoding::Wide] {
        let narrow = line.parts(Word::Narrow, chars);
        let wide = line.parts(Word::Wide, chars);
        prop_assert_eq!(sizes(Word::Wide).line, sizes(Word::Narrow).line.saturating_add(4));
        for ((at, data), (wide_at, wide_data)) in narrow.iter().zip(&wide).skip(1) {
            prop_assert_eq!((at.saturating_add(4), data), (*wide_at, wide_data));
        }
        let numbers = |part: &[(u32, Vec<u8>)]| part.iter().take(1).flat_map(|(_, data)| data.iter().copied()).collect::<Vec<u8>>();
        let (short, long) = (numbers(&narrow), numbers(&wide));
        prop_assert_eq!(&short[4..24], &long[4..24]);
        prop_assert_eq!(&long[24..28], &[0; 4][..]);
        prop_assert_eq!(&short[24..], &long[28..]);
        }
        prop_assert_eq!(sizes(Word::Wide).line_of(Encoding::Wide), 284);
        prop_assert_eq!(sizes(Word::Narrow).line_of(Encoding::Wide), 280);
    }

    #[test]
    fn prop_all_controls_of_a_line_are_told_in_order(line in prop::sample::select((0..MIXER_LINES.len()).collect::<Vec<_>>()), extra in 0..2_u32) {
        let (mut memory, mut mixers) = (Window::default(), Mixers::default());
        let handle = open(&mut memory, &mut mixers, 0);
        let line = &MIXER_LINES[line];
        let count = u32::try_from(line.controls.len()).unwrap().saturating_add(extra);
        let array = OUT.saturating_add(24);
        let bytes: Vec<u8> = [24, line.words[LINE_ID_AT], 0, count, 148, array].iter().flat_map(|word: &u32| word.to_le_bytes()).collect();
        Guest::sole(&mut memory).write(Va::new(OUT), &bytes).unwrap();
        let answer = mixer_get_line_controls_a(view(&mut memory, &mut mixers, 0), (Mixer(handle), MixerControlsAt::narrow(Va::new(OUT)), Flags(0)));
        if extra > 0 {
            prop_assert!(answer.is_err());
            return Ok(());
        }
        prop_assert_eq!(answer.map(|answer| answer.value), Ok(0));
        for (index, control) in (0_u32..).zip(line.controls) {
            prop_assert_eq!(Guest::sole(&mut memory).words::<5>(Va::new(array.saturating_add(index.saturating_mul(148)))), Ok(control.words));
        }
    }
}

proptest! {
    #[test]
    fn prop_a_wide_line_is_found_by_its_number(id: u32) {
        let (mut memory, mut mixers) = (Window::default(), Mixers::default());
        let handle = open(&mut memory, &mut mixers, 0);
        let bytes: Vec<u8> = [280, 0, 0, id].iter().flat_map(|word: &u32| word.to_le_bytes()).collect();
        Guest::sole(&mut memory).write(Va::new(OUT), &bytes).unwrap();
        let answer = mixer_get_line_info_w(view(&mut memory, &mut mixers, 0), (Mixer(handle), MixerLineAt::narrow(Va::new(OUT)), Flags(2)));
        let known = MIXER_LINES.iter().any(|line| line.words[LINE_ID_AT] == id);
        prop_assert_eq!(answer.map(|answer| answer.value), Ok(if known { 0 } else { 0x400 }));
    }
}

/// 何も開いていない waveOut の表。
struct NoWave;

impl crate::waveinfo::Opening for NoWave {
    fn route(&self) -> Option<crate::wave::open::Route> {
        None
    }
}

proptest! {
    #[test]
    fn prop_an_object_names_the_mixer(kind in 0_u32..16, object in prop_oneof![0_u32..3, Just(0xFFFF_FFFF_u32)], low in prop_oneof![Just(0_u32), 1_u32..0x100]) {
        let (mut memory, mixers) = (Window::default(), Mixers::default());
        let (waves, midi) = (sake_ordered::BTreeMap::<u32, NoWave>::new(), crate::midi::Ports::default());
        let state = Identity { guest: Guest::sole(&mut memory), mixers: &mixers, waves: &waves, midi: &midi, speakers: true };
        let answer = mixer_get_id(state, (Mixer(object), Va::new(OUT), Flags((kind << 28) | low))).unwrap();
        if low != 0 {
            prop_assert_eq!(answer.value, 10);
        } else {
            let mut guest = Guest::sole(&mut memory);
            let [id] = guest.words::<1>(Va::new(OUT)).unwrap();
            prop_assert_eq!(id, if answer.value == 0 { 0 } else { u32::MAX });
            prop_assert!(matches!(answer.value, 0 | 2 | 5 | 6 | 11));
        }
    }
}
