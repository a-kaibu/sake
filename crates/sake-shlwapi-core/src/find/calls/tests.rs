//! 探す処理の性質: 字の中の探す列は、初めの位置の番地を返し、準備で決まる最後のエラーを持つ。

use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use super::{Finding, Prepared, StrRStrIW, StrStrA, StrStrW, prepared};
use crate::testing::{place, process};
use crate::view::Texts;

/// `text` と `wanted` を置いたメモリ。番地は 0x1000 と 0x2000。
fn memory(text: &str, wanted: &str, wide: bool) -> BTreeMap<u32, u8> {
    let mut memory = BTreeMap::new();
    for (at, string) in [(0x1000, text), (0x2000, wanted)] {
        let bytes: Vec<u8> = if wide { string.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() } else { string.bytes().chain([0]).collect() };
        place(&mut memory, Va::new(at), &bytes);
    }
    memory
}

fn searching(memory: &mut BTreeMap<u32, u8>) -> Texts<'_> {
    Texts { guest: Guest::new(memory, process()), code_page: CodePage::Western }
}

/// 準備を `reply` で済ませた答え。
fn finish<S: super::Search>(memory: &mut BTreeMap<u32, u8>, args: S::Args, reply: Prepared) -> Option<Answer> {
    let Ok(Step::Ask(_, next)) = Finding::<S>::start(searching(memory), args) else { return None };
    let Ok(Step::Done(answer)) = Finding::<S>::resume(searching(memory), next, reply) else { return None };
    Some(answer)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn an_ascii_needle_is_found_at_its_first_place(text in "[a-c]{0,8}", wanted in "[a-c]{1,3}", sorted: bool) {
        let reply = Prepared { converted: None, sorted };
        let at = |offset: Option<usize>, width: u32| match offset {
            Some(place) => u32::try_from(place).unwrap().saturating_mul(width).saturating_add(0x1000),
            None => 0,
        };
        let expected = |value| Some(match prepared(reply, false) {
            Some(error) => Answer::fail(error, value),
            None => Answer::new(value),
        });
        let narrow = finish::<StrStrA>(&mut memory(&text, &wanted, false), (Va::new(0x1000), Va::new(0x2000)), reply);
        prop_assert_eq!(narrow, expected(at(text.find(&wanted), 1)));
        let wide = finish::<StrStrW>(&mut memory(&text, &wanted, true), (Va::new(0x1000), Va::new(0x2000)), reply);
        prop_assert_eq!(wide, expected(at(text.find(&wanted), 2)));
        let last = finish::<StrRStrIW>(&mut memory(&text, &wanted, true), (Va::new(0x1000), Va::new(0), Va::new(0x2000)), reply);
        prop_assert_eq!(last, expected(at(text.rfind(&wanted), 2)));
    }

    #[test]
    fn a_null_argument_asks_nothing(null_text: bool) {
        let args = if null_text { (Va::new(0), Va::new(0x2000)) } else { (Va::new(0x1000), Va::new(0)) };
        let mut memory = memory("a", "a", true);
        prop_assert_eq!(Finding::<StrStrW>::start(searching(&mut memory), args), Ok(Step::Done(Answer::new(0))));
    }

    #[test]
    fn the_later_preparation_decides_the_error(converted: bool, sorted: bool, sorts_last: bool) {
        let loaded = converted.then_some(WinError::FILE_NOT_FOUND);
        let expected = if sorted && (sorts_last || !converted) { Some(WinError::SUCCESS) } else { loaded };
        prop_assert_eq!(prepared(Prepared { converted: loaded, sorted }, sorts_last), expected);
    }
}
