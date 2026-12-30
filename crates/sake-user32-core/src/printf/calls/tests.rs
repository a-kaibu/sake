use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::word::Word;

use super::*;
use crate::testing::{guest_of, memory_at};

const OUT: u32 = 0x1000;
const FORMAT: u32 = 0x2000;
const ARGS: u32 = 0x3000;
const TEXT: u32 = 0x4000;

/// `format` と引数の語 `args` と文字列 `text` で書いた出力と、返す数。
fn written(format: &str, args: &[u32], text: &str) -> (Vec<u8>, Result<Answer, Halt>) {
    let mut memory = memory_at(ARGS, args);
    memory.extend((OUT..OUT.saturating_add(64)).map(|at| (at, 0xAA)));
    for (at, strings) in [(FORMAT, format), (TEXT, text)] {
        for (at, byte) in (at..).zip(strings.bytes().chain([0])) {
            memory.insert(at, byte);
        }
    }
    let view = View { guest: guest_of(&mut memory), code_page: CodePage::Western, width: Word::Narrow };
    let answer = wvsprintf_a(view, (Va::new(OUT), Va::new(FORMAT), Va::new(ARGS)));
    let out = (OUT..).map(|at| memory.get(&at).copied()).take_while(|byte| byte.is_some_and(|byte| byte != 0)).flatten().collect();
    (out, answer)
}

proptest! {
    #[test]
    fn a_number_is_written(value in any::<u32>(), width in 0_usize..20) {
        let (out, answer) = written(&format!("<%{width}u>"), &[value], "");
        let expected = format!("<{value:>width$}>").into_bytes();
        prop_assert_eq!(answer, Ok(Answer::new(u32::try_from(expected.len()).expect("短い"))));
        prop_assert_eq!(out, expected);
    }

    #[test]
    fn a_string_is_written(text in "[a-z]{0,20}") {
        let (out, answer) = written("%s!", &[TEXT], &text);
        prop_assert_eq!(answer, Ok(Answer::new(u32::try_from(text.len().saturating_add(1)).expect("短い"))));
        prop_assert_eq!(out, format!("{text}!").into_bytes());
    }
}
