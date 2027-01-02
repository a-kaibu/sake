use super::{CodePage, RUN, Rules, number, sort_key, sort_key_general};
use core::cmp::Ordering;

use proptest::prelude::*;

use super::primary::primaries;
use super::{Pair, compare_keys};
use crate::codepage::is_lead;

/// 一バイトのキーは一般の手順と同じ。932 の 0x80 以上の一バイトは一般の手順の扱わない、測ったキー ([`super::single_byte_key`])。
#[test]
fn single_byte_keys_match_the_general_encoder() {
    for (code_page, last) in [(CodePage::Western, u8::MAX), (CodePage::Japanese, 0x7F)] {
        for (ignore_case, string_sort) in [(false, false), (false, true), (true, false), (true, true)] {
            let rules = Rules { ignore_case, string_sort, numbers: false, ignore_symbols: false, code_page };
            for byte in 0..=last {
                assert_eq!(sort_key(&[byte], rules), sort_key_general(&[byte], rules));
            }
        }
    }
}

/// 0x5C のキー: 英語 (米国) は 07 41、日本語 (日本) は 07 9A (guest/sortkey.golden と 808 の日本語の環境の測定)。
/// 他の文字は同じ表。
#[test]
fn the_japanese_yen_sorts_where_measured() {
    let key = |text: &[u8], code_page| sort_key(text, Rules { ignore_case: false, string_sort: false, numbers: false, ignore_symbols: false, code_page });
    assert_eq!(key(b"\\", CodePage::Western), Some(vec![0x07, 0x41, 1, 1, 1, 1, 0]));
    assert_eq!(key(b"\\", CodePage::Japanese), Some(vec![0x07, 0x9A, 1, 1, 1, 1, 0]));
    assert_eq!(key(b"aB-", CodePage::Japanese), key(b"aB-", CodePage::Western));
}

proptest! {
    /// 19 字までの数字の並びの重みは、数の順、同じ数なら長い方が前に並ぶ。長さは偶数で、区切りの 01 を含まない。
    #[test]
    fn digit_runs_order(first in "0{0,4}[0-9]{1,15}", second in "0{0,4}[0-9]{1,15}") {
        let (one, one_len) = number(first.as_bytes()).unwrap_or_default();
        let (other, other_len) = number(second.as_bytes()).unwrap_or_default();
        prop_assert_eq!((one_len, other_len), (first.len().min(RUN), second.len().min(RUN)));
        prop_assert!(one.len() % 2 == 0 && !one.contains(&1));
        let value = |text: &str| text.parse::<u128>().unwrap_or_default();
        let expected = value(&first).cmp(&value(&second)).then(second.len().cmp(&first.len()));
        prop_assert_eq!(one.cmp(&other), expected);
    }
}

/// 一つの地域の、大文字と小文字だけを選ぶ決まり。
fn rules(page: CodePage, ignore_case: bool) -> Rules {
    Rules { ignore_case, string_sort: false, numbers: false, ignore_symbols: false, code_page: page }
}

fn pages() -> impl Strategy<Value = CodePage> {
    prop::sample::select(vec![CodePage::Japanese, CodePage::Western])
}

proptest! {
    #[test]
    fn lead_bytes_are_two_ranges(byte: u8) {
        prop_assert_eq!(is_lead(byte), (0x81..=0x9F).contains(&byte) || (0xE0..=0xFC).contains(&byte));
    }

    #[test]
    fn letters_have_the_same_key_in_either_case_when_case_is_ignored(text in "[a-z]{1,12}", page in pages()) {
        let lower = sort_key(text.as_bytes(), rules(page, true));
        prop_assert!(lower.as_ref().is_some_and(|key| key.ends_with(&[0])));
        prop_assert_eq!(sort_key(text.to_ascii_uppercase().as_bytes(), rules(page, true)), lower);
    }

    #[test]
    fn comparing_both_ways_gives_the_reverse_order(first in "[ -~]{0,8}", second in "[ -~]{0,8}", page in pages(), ignore_case: bool) {
        let rules = rules(page, ignore_case);
        let ahead = compare_keys(Pair { first: first.as_bytes(), second: second.as_bytes() }, rules);
        let back = compare_keys(Pair { first: second.as_bytes(), second: first.as_bytes() }, rules);
        prop_assert_eq!(ahead, back.map(Ordering::reverse));
        let same = compare_keys(Pair { first: first.as_bytes(), second: first.as_bytes() }, rules);
        prop_assert!(same.is_none_or(|order| order == Ordering::Equal));
    }

    #[test]
    fn letters_have_whole_primary_weights(text in "[A-Za-z]{0,12}") {
        let found = primaries(text.as_bytes(), rules(CodePage::Japanese, true));
        prop_assert!(found.is_some_and(|found| !found.cut && found.known.len() == text.len().saturating_mul(2)));
    }
}
