//! 表示言語の一覧の性質。Windows との照合は guest/region.c の縦断試験。

use std::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;
use sake_winapi::args::{Flags, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::{Language, Preferred, Speaking, found, get_system_preferred, get_thread_preferred, get_thread_ui_language, merged, set_thread_preferred};
use crate::codepage::CodePage;

fn thread() -> ThreadId {
    ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn language(name: &str) -> Language {
    found(&units(name), false).unwrap()
}

fn names(list: &[Language]) -> Vec<&str> {
    list.iter().map(|language| language.name.as_str()).collect()
}

#[test]
fn a_neutral_language_follows_the_name() {
    assert_eq!(language("ja-JP").neutral().map(|n| n.map(|n| (n.name, n.id))), Ok(Some(("ja".to_owned(), 0x11))));
    assert_eq!(language("zh-Hans").neutral().map(|n| n.map(|n| n.name)), Ok(Some("zh".to_owned())));
    assert_eq!(language("ja").neutral(), Ok(None));
    assert!(language("zh-TW").neutral().is_err());
}

#[test]
fn a_list_merges_the_system_language() {
    let cases = [
        (&["en-US", "ja-JP"][..], false, "en-US en ja-JP"),
        (&["en-US", "ja-JP"][..], true, "en-US en ja-JP ja"),
        (&["en-GB"][..], false, "en-GB en-US en"),
        (&["en-GB"][..], true, "en-GB en en-US"),
    ];
    for (own, neutrals, expected) in cases {
        let own: Vec<Language> = own.iter().map(|name| language(name)).collect();
        assert_eq!(merged(&own, &language("en-US"), neutrals).map(|list| names(&list).join(" ")), Ok(expected.to_owned()));
    }
}

/// 番地 `at` に UTF-16 の文字列の並びを置く。
fn put(memory: &mut sake_ordered::BTreeMap<u32, u8>, at: u32, texts: &[&str]) {
    let bytes = texts.iter().flat_map(|text| text.encode_utf16().chain([0])).chain([0]).flat_map(u16::to_le_bytes);
    memory.extend((at..).zip(bytes));
}

const LIST: u32 = 0x1000;
const COUNT: u32 = 0x2000;
const BUFFER: u32 = 0x3000;
const SIZE: u32 = 0x4000;

/// 読み書きできる 0xCC で埋めたメモリ。
fn filled() -> sake_ordered::BTreeMap<u32, u8> {
    (LIST..SIZE.saturating_add(16)).map(|at| (at, 0xCC)).collect()
}

fn read(memory: &sake_ordered::BTreeMap<u32, u8>, at: u32, len: u32) -> Vec<u8> {
    (at..at.saturating_add(len)).map(|at| memory.get(&at).copied().unwrap_or(0xCC)).collect()
}

proptest! {
    #[test]
    fn a_merged_list_keeps_the_order_and_adds_the_system(pick in proptest::sample::subsequence(vec!["ja-JP", "fr-FR", "de-DE", "en-US", "en-GB"], 0..6), neutrals in any::<bool>()) {
        let own: Vec<Language> = pick.iter().map(|name| language(name)).collect();
        let list = merged(&own, &language("en-US"), neutrals).unwrap();
        let listed = names(&list);
        let kept: Vec<&str> = listed.iter().copied().filter(|name| pick.contains(name)).collect();
        prop_assert_eq!(kept.as_slice(), pick.as_slice());
        prop_assert!(listed.contains(&"en-US") && listed.contains(&"en"));
        prop_assert!(listed.iter().enumerate().all(|(at, name)| !listed.iter().skip(at.saturating_add(1)).any(|other| other == name)));
    }

    #[test]
    fn a_set_list_is_read_back(pick in proptest::sample::subsequence(vec!["ja-JP", "fr-FR", "de-DE", "it-IT", "es-ES", "ko-KR"], 1..6), room in 0_u32..64) {
        let mut memory = filled();
        put(&mut memory, LIST, &pick);
        memory.extend((SIZE..).zip(room.to_le_bytes()));
        let mut preferred = Preferred::default();
        let set = set_thread_preferred(Speaking { code_page: CodePage::Western, thread: thread(), preferred: &mut preferred, guest: Guest::sole(&mut memory) }, (Number(8), Va::new(LIST), Va::new(COUNT)));
        prop_assert_eq!(set, Ok(Answer::new(1)));
        prop_assert_eq!(read(&memory, COUNT, 4), u32::try_from(pick.len()).unwrap().to_le_bytes());
        let answer = get_thread_preferred(Speaking { code_page: CodePage::Western, thread: thread(), preferred: &mut preferred, guest: Guest::sole(&mut memory) }, (Flags(0x48), Va::new(COUNT), Va::new(BUFFER), Va::new(SIZE))).unwrap();
        let mut expected: Vec<u8> = pick.iter().flat_map(|text| text.encode_utf16().chain([0])).flat_map(u16::to_le_bytes).collect();
        expected.extend([0, 0]);
        let needed = u32::try_from(expected.len() / 2).unwrap();
        prop_assert_eq!(read(&memory, SIZE, 4), needed.to_le_bytes());
        prop_assert_eq!(answer.value == 1, room >= needed);
        if answer.value == 1 {
            prop_assert_eq!(read(&memory, BUFFER, needed.saturating_mul(2)), expected);
        }
    }

    #[test]
    fn a_system_list_is_one_language(ids in any::<bool>()) {
        let mut memory = filled();
        memory.extend((SIZE..).zip(32_u32.to_le_bytes()));
        let mut preferred = Preferred::default();
        let flags = Flags(if ids { 4 } else { 8 });
        let answer = get_system_preferred(Speaking { code_page: CodePage::Western, thread: thread(), preferred: &mut preferred, guest: Guest::sole(&mut memory) }, (flags, Va::new(COUNT), Va::new(BUFFER), Va::new(SIZE)));
        prop_assert_eq!(answer, Ok(Answer::new(1)));
        prop_assert_eq!(read(&memory, COUNT, 4), 1_u32.to_le_bytes());
    }
}

proptest! {
    #[test]
    fn the_ui_language_follows_the_thread_list(pick in proptest::sample::subsequence(vec!["ja-JP", "fr-FR", "de-DE", "it-IT"], 0..4)) {
        let mut memory = filled();
        let mut preferred = Preferred::default();
        let list: Vec<Language> = pick.iter().map(|name| language(name)).collect();
        let expected = list.first().map(|first| first.id);
        preferred.0.insert(thread(), list);
        let answer = get_thread_ui_language(Speaking { code_page: CodePage::Western, thread: thread(), preferred: &mut preferred, guest: Guest::sole(&mut memory) }, ()).unwrap();
        prop_assert_eq!(answer.value, match expected {
            Some(id) => id,
            None => 0x409,
        });
    }
}
