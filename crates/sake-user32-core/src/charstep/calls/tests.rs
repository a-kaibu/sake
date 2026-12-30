//! 文字を進む・戻る関数の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{CodePageNumber, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Leads, View, char_next_a, char_next_ex_a, char_next_w, char_prev_a, char_prev_ex_a, char_prev_w};
use crate::testing::{guest_of, memory_at};

const AT: u32 = 0x0001_0000;

fn leads(page: u16, _: CodePage) -> Option<Leads> {
    (page != 7).then_some(&[(0x81, 0x9F)][..])
}

fn value(answer: Result<Answer, Halt>) -> Option<u32> {
    answer.ok().map(|answer| answer.value)
}

fn view(memory: &mut BTreeMap<u32, u8>, thread_acp: Option<u32>) -> View<'_> {
    View { ansi: CodePage::Western, leads, thread_acp, guest: guest_of(memory) }
}

proptest! {
    /// 先頭のバイトと次のバイトは一字で、進んで戻ると同じ位置。使えないコードページは先頭のバイトが無いのと同じには戻らない。
    #[test]
    fn characters_step_over_lead_bytes_and_marks(first in 0x81u8..0x9F, second in 1u8..0x80) {
        let mut memory = memory_at(AT, &[u32::from_le_bytes([first, second, 0, 0])]);
        let start = Va::new(AT);
        let end = Va::new(AT + 2);
        prop_assert_eq!(value(char_next_a(view(&mut memory, None), (start,))), Some(AT + 2));
        prop_assert_eq!(value(char_next_ex_a(view(&mut memory, Some(932)), (CodePageNumber(3), start, Flags(0)))), Some(AT + 2));
        prop_assert_eq!(value(char_next_ex_a(view(&mut memory, None), (CodePageNumber(3), start, Flags(0)))), None);
        prop_assert_eq!(value(char_next_ex_a(view(&mut memory, None), (CodePageNumber(7), start, Flags(0)))), Some(AT + 1));
        prop_assert_eq!(value(char_prev_a(view(&mut memory, None), (start, end))), Some(AT));
        prop_assert_eq!(value(char_prev_ex_a(view(&mut memory, None), (CodePageNumber(0), start, end, Flags(0)))), Some(AT));
        prop_assert_eq!(value(char_next_w(view(&mut memory, None), (start,))), Some(AT + 2));
        prop_assert_eq!(value(char_prev_w(view(&mut memory, None), (start, end))), Some(AT));
        prop_assert_eq!(value(char_prev_w(view(&mut memory, None), (start, Va::new(AT + 1)))), None);
    }
}
