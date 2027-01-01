//! 動画の装置の構造体の命令の読み方。

use proptest::prelude::*;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::word::Word;

use super::*;
use crate::testing::Window;

/// 語の並びの構造体の命令を読む (幅は 32 ビット)。
fn asked(words: [u32; 5], number: u32, flags: u32) -> Result<Result<MovieCommand, Code>, Halt> {
    let mut memory = Window::default();
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    Guest::sole(&mut memory).write(Va::new(Window::BASE), &bytes).expect("構造体を書く");
    movie_command(&mut Guest::sole(&mut memory), Params { width: Word::Narrow, at: Va::new(Window::BASE) }, Message { number, flags })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_movie_commands_follow_their_flags(words in prop::array::uniform5(0u32..12), flags in prop_oneof![0u32..8, Just(0x100), Just(0x400), Just(0x402), Just(0x0015_0000), Just(0x0005_0000)]) {
        let [callback, second, third, ..] = words;
        let flag = |bits: u32| flags == bits;
        let refusal = Err(Halt::Refused(MciCase::UnmeasuredMciFlags.into()));
        let window = (flags & NOTIFY != 0).then_some(Hwnd(callback));
        let pause = if flags <= 2 { Ok(Ok(MovieCommand::Pause { notify: window })) } else { refusal };
        prop_assert_eq!(asked(words, MCI_PAUSE, flags), pause);
        let resume = if flags <= 2 { Ok(Ok(MovieCommand::Resume { notify: window })) } else { refusal };
        prop_assert_eq!(asked(words, MCI_RESUME, flags), resume);
        let stop = if flag(NOTIFY) || flag(WAIT) { Ok(Ok(MovieCommand::Stop { notify: window })) } else { refusal };
        prop_assert_eq!(asked(words, MCI_STOP, flags), stop);
        let play = if flags & !(NOTIFY | FROM) == 0 && (flags & FROM == 0 || second == 0) {
            Ok(Ok(MovieCommand::Play { asked: Replay { from: flags & FROM != 0, notify: flags & NOTIFY != 0 }, callback: Hwnd(callback) }))
        } else {
            refusal
        };
        prop_assert_eq!(asked(words, MCI_PLAY, flags), play);
        let status = if flag(ITEM) { Ok(Ok(MovieCommand::Status(third))) } else { refusal };
        prop_assert_eq!(asked(words, MCI_STATUS, flags), status);
        let capability = if flag(ITEM) { Ok(Ok(MovieCommand::Capability(third))) } else { refusal };
        prop_assert_eq!(asked(words, MCI_GETDEVCAPS, flags), capability);
        let target = if flag(WINDOW_FLAGS) && third == 0 { Ok(Ok(MovieCommand::Window(Hwnd(second)))) } else { refusal };
        prop_assert_eq!(asked(words, MCI_WINDOW, flags), target);
        let [_, left, top, width, height] = words;
        let put = if flag(PUT_FLAGS) { Ok(Ok(MovieCommand::Put([left, top, width, height]))) } else { refusal };
        prop_assert_eq!(asked(words, MCI_PUT, flags), put);
        let close = if flags == 0 || flag(WAIT) { Ok(Ok(MovieCommand::Close)) } else { Err(Halt::Refused(MciCase::UnmeasuredMciCommand.into())) };
        prop_assert_eq!(asked(words, MCI_CLOSE, flags), close);
        let set = asked(words, MCI_SET, flags);
        match flags {
            0 | 2 => prop_assert_eq!(set, Ok(Err(Code::UnsupportedFunction))),
            0x400 | 0x402 => prop_assert_eq!(set.is_ok(), !matches!(TimeFormat::of(second), Asked::Unmeasured)),
            _ => prop_assert_eq!(set, refusal),
        }
        if flags == 0 {
            prop_assert_eq!(asked(words, MCI_WHERE, flags), Ok(Err(Code::MissingParameter)));
        }
    }
}
