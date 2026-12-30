use proptest::prelude::*;

use sake_winapi::args::{DataLength, ErrorCode};
use sake_winapi::guest::{Guest, Va};

use super::{Texts, mci_get_error_string_a, mci_get_error_string_w, mci_text_of, text_of, wave_out_get_error_text_a, wave_out_get_error_text_w};
use crate::testing::Window;

/// 期待する入れ物の中身: 文の `room` - 1 文字までと 0。
fn cut(message: &str, room: u32) -> Vec<u8> {
    let mut bytes: Vec<u8> = message.bytes().zip(1..room).map(|(byte, _)| byte).collect();
    bytes.push(0);
    bytes
}

fn wide(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().flat_map(|&byte| [byte, 0]).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_texts_are_cut_to_the_room(error in prop_oneof![0..40_u32, 0x100..0x120_u32, any::<u32>()], size in 0..80_u32) {
        let args = (ErrorCode(error), Va::new(Window::BASE), DataLength(size));
        let wave = text_of(error).map_or("", |message| message);
        for wide_text in [false, true] {
            let mut memory = Window::default();
            let call = if wide_text { wave_out_get_error_text_w } else { wave_out_get_error_text_a };
            let mut counted = false;
            let value = call(Texts { guest: Guest::sole(&mut memory), counted: &mut counted, next: 0 }, args).map(|answer| answer.value);
            prop_assert_eq!(counted, size != 0 && text_of(error).is_some());
            let want = if size == 0 { Vec::new() } else if wide_text { wide(&cut(wave, size)) } else { cut(wave, size) };
            prop_assert_eq!(value, Ok(if size == 0 || text_of(error).is_some() { 0 } else { 9 }));
            prop_assert_eq!(memory.written(), want);
        }
        let mut memory = Window::default();
        let value = mci_get_error_string_a(Guest::sole(&mut memory), args).map(|answer| answer.value);
        let found = mci_text_of(error);
        prop_assert_eq!(value, Ok(u32::from(found.is_some() && size != 1)));
        let want = match found {
            Some(message) if size == 0 => message.as_bytes().to_vec(),
            Some(message) => cut(message, size),
            None => vec![0],
        };
        prop_assert_eq!(memory.written(), want);
        let mut memory = Window::default();
        let value = mci_get_error_string_w(Guest::sole(&mut memory), args);
        match found.filter(|_| size >= 2) {
            Some(message) => {
                prop_assert_eq!(value.map(|answer| answer.value), Ok(1));
                prop_assert_eq!(memory.written(), wide(&cut(message, size)));
            }
            None => prop_assert!(value.is_err()),
        }
    }
}
