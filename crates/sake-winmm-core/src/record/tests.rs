//! 録音の関数の性質。

use proptest::prelude::*;
use sake_winapi::args::{DataLength, DeviceNumber, Flags, Handle};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::SizeT;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::caps::{CapsArgs, midi_in_get_dev_caps, wave_in_get_dev_caps_a, wave_in_get_dev_caps_w};
use super::handle::{closed_input, input_message, midi_in_get_id, wave_in_get_id, wave_in_get_position};
use super::header::{
    midi_in_add_buffer, midi_in_prepare_header, midi_in_unprepare_header, wave_in_add_buffer, wave_in_prepare_header, wave_in_unprepare_header,
};
use super::open::{Asked, MidiInOpen, WaveInOpen};
use crate::testing::Window;

const AT: Va = Va::new(Window::BASE);

type CapsCall = fn(Guest<'_>, CapsArgs) -> Result<Answer, Halt>;

/// 番地の語。
fn word(memory: &mut Window, at: u32) -> u32 {
    let mut guest = Guest::sole(memory);
    let [word] = guest.words::<1>(Va::new(at)).unwrap();
    word
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn prop_only_the_mapper_has_caps(device in prop_oneof![0_u64..3, Just(0xFFFF_FFFF_u64)], size in 0_u32..120) {
        let calls: [(CapsCall, u32); 3] = [(wave_in_get_dev_caps_a, 96), (wave_in_get_dev_caps_w, 80), (midi_in_get_dev_caps, 0)];
        for (call, length) in calls {
            let mut memory = Window::default();
            let answer = call(Guest::sole(&mut memory), (SizeT(device), AT, DataLength(size))).unwrap();
            let mapper = device == 0xFFFF_FFFF && length != 0;
            prop_assert_eq!(answer.value, if size == 0 || mapper { 0 } else { 2 });
            prop_assert_eq!(memory.written().len(), if size != 0 && mapper { usize::try_from(size.min(length)).unwrap() } else { 0 });
        }
    }

    #[test]
    fn prop_no_handle_is_an_open_input(handle: u32, out in prop_oneof![Just(0_u32), any::<u32>()], message: u32) {
        let (handle, out) = (Handle(handle), Va::new(out));
        prop_assert_eq!(closed_input((), (handle,)).unwrap(), Answer::new(5));
        prop_assert_eq!(midi_in_get_id((), (handle, out)).unwrap(), Answer::new(5));
        let refused = Answer::new(if out.get() == 0 { 11 } else { 5 });
        prop_assert_eq!(wave_in_get_id((), (handle, out)).unwrap(), refused);
        prop_assert_eq!(wave_in_get_position((), (handle, out, Flags(0))).unwrap(), refused);
        prop_assert_eq!(input_message((), (handle, Flags(message), SizeT(0), SizeT(0))).unwrap(), Answer::new(2));
    }

    #[test]
    fn prop_headers_are_judged_by_their_flags(flags in 0_u32..0x80, size in 0_u32..80, handle: u32) {
        type Call = fn(Guest<'_>, super::header::HeaderArgs) -> Result<Answer, sake_winapi::step::Halt>;
        let calls: [(Call, u32, u32, bool); 6] = [
            (wave_in_prepare_header, 32, 0x1F, true),
            (wave_in_unprepare_header, 32, 0x1F, false),
            (wave_in_add_buffer, 32, 0x1F, false),
            (midi_in_prepare_header, 28, 0x2F, true),
            (midi_in_unprepare_header, 28, 0x2F, false),
            (midi_in_add_buffer, 28, 0x2F, false),
        ];
        for (call, smallest, accepted, prepares) in calls {
            let mut memory = Window::default();
            Guest::sole(&mut memory).write_words(Va::new(Window::BASE + 16), &[flags]).unwrap();
            let answer = call(Guest::sole(&mut memory), (Handle(handle), AT, DataLength(size))).unwrap();
            let taken = size >= smallest && flags & !accepted == 0;
            prop_assert_eq!(answer.value == 11, !taken);
            let cleared = taken && prepares && flags & 2 == 0;
            prop_assert_eq!(word(&mut memory, Window::BASE + 16), if cleared { 0 } else { flags });
        }
    }

    #[test]
    fn prop_no_input_can_be_opened(flags in 0_u32..0x80, device: u32, out: bool) {
        let mut memory = Window::default();
        let out = if out { AT } else { Va::new(0) };
        let call = (SizeT(0), SizeT(0), Flags(flags));
        for step in [
            WaveInOpen::start(Guest::sole(&mut memory), (out, DeviceNumber(device), AT, call.0, call.1, call.2)).unwrap(),
            MidiInOpen::start(Guest::sole(&mut memory), (out, DeviceNumber(device), call.0, call.1, call.2)).unwrap(),
        ] {
            match step {
                Step::Done(answer) => prop_assert!(matches!(answer.value, 2 | 10 | 11)),
                Step::Ask(Asked::Window(_), _) => prop_assert!(false, "窓への知らせでない"),
            }
        }
    }
}

/// 窓への知らせは、窓を調べる。
#[test]
fn a_window_is_looked_up_first() {
    let mut memory = Window::default();
    let step = WaveInOpen::start(Guest::sole(&mut memory), (AT, DeviceNumber(0), AT, SizeT(7), SizeT(0), Flags(0x0001_0000))).unwrap();
    let Step::Ask(Asked::Window(_), next) = step else { panic!("窓を調べていない") };
    assert_eq!(WaveInOpen::resume(Guest::sole(&mut memory), next, false).unwrap(), Step::Done(Answer::new(11)));
}
