//! 答えの入れ物への書き方。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::encoding::Encoding;
use sake_winapi::guest::{Guest, Va};

use super::*;
use crate::testing::Window;

/// 大きさ `size` の入れ物へ `said` を書いた結果と、書かれた文字の単位。
fn written(wide: bool, size: u32, said: &Said) -> (Result<(), Code>, Vec<u16>) {
    let mut memory = Window::default();
    let buffer = Buffer { chars: if wide { Encoding::Wide } else { Encoding::Ansi }, at: Va::new(Window::BASE), size };
    let result = buffer.answer(&mut Guest::sole(&mut memory), CodePage::Western, said).expect("書ける");
    let bytes = memory.written();
    let units = if wide {
        bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect()
    } else {
        bytes.into_iter().map(u16::from).collect()
    };
    (result, units)
}

/// 単位の並びの初めの 0 の前までの文。
fn text_of(units: &[u16]) -> String {
    units.iter().take_while(|unit| **unit != 0).map(|unit| char::from_u32(u32::from(*unit)).expect("ASCII")).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_answers_fit_the_buffer(name in "[A-Za-z0-9:.]{0,30}", number: u32, size in 0u32..40, wide: bool) {
        let room = usize::try_from(size.saturating_sub(1)).expect("大きさ");
        let (result, units) = written(wide, size, &Said::File(name.clone()));
        let short = size == 0 || name.len() > room;
        prop_assert_eq!(result, if short { Err(Code::AnswerOverflow) } else { Ok(()) });
        let kept: String = if size == 0 { String::new() } else { name.chars().take(room).collect() };
        prop_assert_eq!(text_of(&units), kept);
        prop_assert!(units.len() <= usize::try_from(size.max(1)).expect("大きさ"));

        let (result, units) = written(wide, size, &Said::Number(number));
        let fits = size >= 12;
        prop_assert_eq!(result, if fits || size == 0 { Ok(()) } else { Err(Code::AnswerOverflow) });
        prop_assert_eq!(text_of(&units), if fits { number.to_string() } else { String::new() });

        let (result, units) = written(wide, size, &Said::Word("stopped"));
        prop_assert_eq!(result, Ok(()));
        let kept: String = "stopped".chars().take(room).collect();
        prop_assert_eq!(text_of(&units), if size == 0 { String::new() } else { kept });
    }

    #[test]
    fn prop_a_cleared_buffer_is_empty(size in 0u32..40, wide: bool) {
        let mut memory = Window::default();
        let buffer = Buffer { chars: if wide { Encoding::Wide } else { Encoding::Ansi }, at: Va::new(Window::BASE), size };
        buffer.clear(&mut Guest::sole(&mut memory), CodePage::Western).expect("書ける");
        let expected: &[u8] = if wide { &[0, 0] } else if size == 0 { &[] } else { &[0] };
        prop_assert_eq!(memory.written(), expected);
        let absent = Buffer { at: Va::new(0), ..buffer };
        prop_assert_eq!(absent.answer(&mut Guest::sole(&mut memory), CodePage::Western, &Said::Product).map(|_| ()), Ok(()));
    }

    #[test]
    fn prop_status_words(value: u32, item in 1u32..10) {
        let said = status_answer(Some(Unit::Samples), Reading { item, value });
        match item {
            STATUS_MODE => prop_assert_eq!(said, Said::Word(mode_name(value))),
            STATUS_FORMAT => prop_assert_eq!(said, Said::Word("samples")),
            STATUS_MEDIA | STATUS_READY => prop_assert_eq!(said, Said::Word(truth(value))),
            _ => prop_assert_eq!(said, Said::Number(value)),
        }
        prop_assert_eq!(truth(value) == "false", value == 0);
    }
}
