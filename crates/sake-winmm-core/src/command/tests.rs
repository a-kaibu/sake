//! 構造体の命令の読み方。

use proptest::prelude::*;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::*;
use crate::testing::Window;

/// 語を順に入れた、32 ビットの構造体を `read` で読む。
pub(super) fn reading<T>(words: &[u32], read: impl FnOnce(&mut Guest<'_>, Params) -> T) -> T {
    let mut memory = Window::default();
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    Guest::sole(&mut memory).write(Va::new(Window::BASE), &bytes).expect("構造体を書く");
    read(&mut Guest::sole(&mut memory), Params { width: Word::Narrow, at: Va::new(Window::BASE) })
}

/// 四つの語の構造体の命令を読む。
fn asked(words: [u32; 4], number: u32, flags: u32) -> Result<Result<Asked, Code>, Halt> {
    reading(&words, |guest, params| wave_command(guest, params, Message { number, flags }))
}

/// 測った命令の番号と、受ける旗。
const COMMANDS: [(u32, u32); 9] =
    [(0x804, 0x2), (0x806, 0xF), (0x807, 0x30A), (0x808, 0x3), (0x809, 0x2), (0x80B, 0x102), (0x80D, 0x402), (0x814, 0x312), (0x855, 0x2)];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_only_the_known_flags_are_accepted(index in 0..COMMANDS.len(), flags in prop_oneof![0u32..0x800, any::<u32>()], message in any::<u32>()) {
        let (command, known) = COMMANDS.get(index).copied().expect("表の中");
        let answer = asked([0x1234, 9, 1, 1], command, flags);
        if flags & !known != 0 {
            prop_assert_eq!(answer, Err(Halt::Refused(MciCase::UnmeasuredMciFlags.into())));
        } else if let Ok(Ok(read)) = answer {
            prop_assert_eq!(read.wait, flags & 2 != 0);
            prop_assert_eq!(read.notify, (flags & 1 != 0).then_some(Hwnd(0x1234)));
        }
        let outside = !(0x800..0xC00).contains(&message) || message == 0x9FF;
        if outside {
            prop_assert_eq!(asked([0; 4], message, flags), Ok(Err(Code::UnrecognizedCommand)));
        } else if !COMMANDS.iter().any(|(command, _)| *command == message) {
            prop_assert_eq!(asked([0; 4], message, flags), Err(Halt::Refused(MciCase::UnmeasuredMciCommand.into())));
        }
    }

    #[test]
    fn prop_arguments_are_read_from_the_struct(words in prop::array::uniform4(0u32..16), from: bool, to: bool) {
        let [_, second, third, fourth] = words;
        let command = |message, flags| asked(words, message, flags).map(|read| read.map(|read| read.command));
        let reach = Reach { from: from.then_some(second), to: to.then_some(third) };
        prop_assert_eq!(command(0x806, u32::from(from) << 2 | u32::from(to) << 3), Ok(Ok(WaveCommand::Play(reach))));
        prop_assert_eq!(command(0x807, 0x8), Ok(Ok(WaveCommand::Seek(Goal::At(second)))));
        prop_assert_eq!(command(0x807, 0x100), Ok(Ok(WaveCommand::Seek(Goal::Start))));
        prop_assert_eq!(command(0x807, 0x200), Ok(Ok(WaveCommand::Seek(Goal::End))));
        prop_assert_eq!(command(0x807, 0), Ok(Err(Code::MissingParameter)));
        let unit = Unit::of(second).map(WaveCommand::SetUnit).ok_or(Code::BadTimeFormat);
        prop_assert_eq!(command(0x80D, 0x400), Ok(unit));
        prop_assert_eq!(command(0x80D, 0), Ok(Err(Code::MissingParameter)));
        prop_assert_eq!(command(0x814, 0x100), Ok(Ok(WaveCommand::Status(third, Track::Whole))));
        prop_assert_eq!(command(0x814, 0x110), Ok(Ok(WaveCommand::Status(third, Track::Number(fourth)))));
        prop_assert_eq!(command(0x814, 0x300), Ok(Ok(WaveCommand::Status(third, Track::Start))));
        prop_assert_eq!(command(0x814, 0), Ok(Err(Code::MissingParameter)));
        let value = capability(third).map(WaveCommand::Capability).ok_or(Halt::Refused(MciCase::UnmeasuredMciFlags.into()));
        prop_assert_eq!(command(0x80B, 0x100), value.map(Ok));
    }
}
