//! 変換の関数を偽の触る所で呼ぶ。

use proptest::prelude::*;
use sake_winapi::args::{CharByte, CodePageNumber, DataLength, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Conversions, Length, get_acp, get_cp_info, is_dbcs_lead_byte, is_dbcs_lead_byte_ex, length, multi_byte_to_wide_char, read_bytes, read_units, wide_char_to_multi_byte};
use crate::codepage::{CodePage, cp932};
use crate::testing::Bytes;

const TEXT: u32 = 0x1000;
const WIDE: u32 = 0x2000;
const BACK: u32 = 0x3000;
const UTF8: u32 = 65001;

struct State {
    memory: Bytes,
    run: CodePage,
}

impl Conversions for State {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    fn code_page(&self) -> CodePage {
        self.run
    }

    fn thread_page(&self, code_page: u32) -> Option<u32> {
        Some(code_page)
    }
}

fn state(run: CodePage) -> State {
    State { memory: Bytes::default(), run }
}

fn stored(state: &mut State, at: u32, len: u32) -> Vec<u8> {
    state.guest().read_vec(Va::new(at), sake_mem::guest::host_len(len)).unwrap()
}

/// `text` (終わりの 0 は含めない) を `code_page` で UTF-16 にして、同じコードページで戻す。
fn round_trip(state: &mut State, code_page: u32, text: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let len = u32::try_from(text.len()).unwrap();
    state.memory.put(TEXT, text);
    let number = CodePageNumber(code_page);
    let wide = multi_byte_to_wide_char(state, (number, Flags(0), Va::new(TEXT), DataLength(len), Va::new(WIDE), DataLength(512))).unwrap();
    assert_eq!(wide.error, None);
    let back = wide_char_to_multi_byte(state, (number, Flags(0), Va::new(WIDE), DataLength(wide.value), Va::new(BACK), DataLength(1024), Va::new(0), Va::new(0))).unwrap();
    assert_eq!(back.error, None);
    let wide = stored(state, WIDE, wide.value.saturating_mul(2));
    (wide, stored(state, BACK, back.value))
}

proptest! {
    #[test]
    fn ascii_survives_both_directions(text in "[ -~]{1,64}", run in prop_oneof![Just(CodePage::Western), Just(CodePage::Japanese)], number in prop_oneof![Just(0_u32), Just(3), Just(437), Just(UTF8)]) {
        let mut state = state(run);
        let (wide, back) = round_trip(&mut state, number, text.as_bytes());
        let units: Vec<u8> = text.bytes().flat_map(|byte| [byte, 0]).collect();
        prop_assert_eq!(wide, units);
        prop_assert_eq!(back, text.as_bytes());
    }

    #[test]
    fn utf8_text_survives_both_directions(text in "\\PC{1,32}") {
        let mut state = state(CodePage::Western);
        let (_, back) = round_trip(&mut state, UTF8, text.as_bytes());
        prop_assert_eq!(back, text.as_bytes());
    }

    #[test]
    fn asking_for_the_size_writes_nothing_and_matches(text in "[ -~]{1,64}") {
        let mut state = state(CodePage::Japanese);
        state.memory.put(TEXT, text.as_bytes());
        let len = DataLength(u32::try_from(text.len()).unwrap());
        let asked = multi_byte_to_wide_char(&mut state, (CodePageNumber(0), Flags(0), Va::new(TEXT), len, Va::new(0), DataLength(0)));
        prop_assert_eq!(asked, Ok(Answer::new(len.0)));
        let nothing = state.guest().read_vec(Va::new(WIDE), 1);
        prop_assert!(nothing.is_err());
    }

    #[test]
    fn a_short_buffer_is_filled_to_its_size(text in "[ -~]{2,64}", room in 1_u32..2) {
        let mut state = state(CodePage::Western);
        state.memory.put(TEXT, text.as_bytes());
        let len = DataLength(u32::try_from(text.len()).unwrap());
        let answer = multi_byte_to_wide_char(&mut state, (CodePageNumber(0), Flags(0), Va::new(TEXT), len, Va::new(WIDE), DataLength(room)));
        prop_assert_eq!(answer, Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0)));
        let first = stored(&mut state, WIDE, 2);
        prop_assert_eq!(first, vec![text.as_bytes()[0], 0]);
    }

    #[test]
    fn lead_bytes_follow_the_code_page(byte in any::<u8>()) {
        let mut japanese = state(CodePage::Japanese);
        let expected = Answer::new(u32::from(cp932::is_lead(byte)));
        let passed = CharByte(u32::from(byte));
        prop_assert_eq!(is_dbcs_lead_byte(&mut japanese, (passed,)), Ok(expected));
        prop_assert_eq!(is_dbcs_lead_byte_ex(&mut japanese, (CodePageNumber(932), passed)), Ok(expected));
        let mut western = state(CodePage::Western);
        prop_assert_eq!(is_dbcs_lead_byte(&mut western, (passed,)), Ok(Answer::new(0)));
    }

    #[test]
    fn cp_info_is_eighteen_bytes_and_gives_the_character_size(number in prop_oneof![Just(932_u32), Just(1252), Just(UTF8)]) {
        let mut state = state(CodePage::Western);
        prop_assert_eq!(get_cp_info(&mut state, (CodePageNumber(number), Va::new(WIDE))), Ok(Answer::new(1)));
        let size = stored(&mut state, WIDE, 4)[0];
        prop_assert_eq!(u32::from(size), match number { 932 => 2, 1252 => 1, _ => 4 });
        let last = state.guest().read_vec(Va::new(WIDE), 18);
        prop_assert!(last.is_ok());
    }

    #[test]
    fn reading_follows_the_length(text in prop::collection::vec(1_u8..=255, 1..32), count in 1_u32..16) {
        let mut memory = Bytes::default();
        memory.put(TEXT, &text);
        memory.put(TEXT.saturating_add(u32::try_from(text.len()).unwrap()), &[0, 0, 0]);
        let mut whole = text.clone();
        whole.push(0);
        prop_assert_eq!(read_bytes(Guest::sole(&mut memory), Va::new(TEXT), Length::Terminated), Ok(Some(whole.into())));
        let counted = read_units(Guest::sole(&mut memory), Va::new(TEXT), Length::Counted(count));
        let asked = usize::try_from(count).unwrap();
        let expected = asked.saturating_mul(2) <= text.len().saturating_add(3);
        prop_assert_eq!(counted.map(|units| units.map(|units| units.len())), Ok(expected.then_some(asked)));
        prop_assert_eq!(read_bytes(Guest::sole(&mut memory), Va::new(BACK), Length::Terminated), Ok(None));
    }

    #[test]
    fn lengths_below_minus_one_are_refused(value in any::<u32>()) {
        let read = length(value);
        match value.cast_signed() {
            -1 => prop_assert_eq!(read, Ok(Length::Terminated)),
            count if count > 0 => prop_assert_eq!(read, Ok(Length::Counted(value))),
            _ => prop_assert!(matches!(read, Err(Halt::Refused(_)))),
        }
    }
}

#[test]
fn the_default_page_is_the_one_of_the_run() {
    assert_eq!(get_acp(&mut state(CodePage::Japanese), ()), Ok(Answer::new(932)));
    assert_eq!(get_acp(&mut state(CodePage::Western), ()), Ok(Answer::new(1252)));
}
