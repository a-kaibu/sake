use proptest::prelude::*;

use super::{LONGEST, Unusable, fold, key, refused, too_long};

/// 2 バイトに入る番号の記録。
const BASIC: &str = include_str!("../../../guest/mac/golden/filenames.stdout");
/// 残りの番号の記録。
const PLANES: &str = include_str!("../../../guest/mac/golden/filenames-planes.stdout");

fn number(text: &str) -> u32 {
    u32::from_str_radix(text, 16).unwrap()
}

/// `same 番号 先にあった番号` の行。
fn same() -> impl Iterator<Item = (u32, u32)> {
    BASIC.lines().chain(PLANES.lines()).filter_map(|line| {
        let mut words = line.strip_prefix("same ")?.split(' ');
        Some((number(words.next()?), number(words.next()?)))
    })
}

/// `refused 初め 終わり errno` の範囲。
fn recorded_refusals() -> Vec<(u32, u32)> {
    BASIC
        .lines()
        .chain(PLANES.lines())
        .filter_map(|line| {
            let mut words = line.strip_prefix("refused ")?.split(' ');
            Some((number(words.next()?), number(words.next()?)))
        })
        .collect()
}

fn name(code: u32) -> Vec<u8> {
    char::from_u32(code).unwrap().to_string().into_bytes()
}

/// 記録で同じ名前だった二つは同じ形で、記録を取った区画の中の、ほかの名前とは違う形。
#[test]
fn every_recorded_pair_has_one_key() {
    let pairs: sake_ordered::BTreeMap<u32, u32> = same().collect();
    assert_eq!(pairs.len(), 1997);
    let refused = recorded_refusals();
    for block in (0..0x40).chain([0xE0]) {
        // (2 バイトに入る番号は一つの置き場で、ほかは 4096 ずつの置き場で取った)
        let (from, to) = if block == 0 { (1, 0x1_0000) } else { (block * 0x1000, block * 0x1000 + 0x1000) };
        if (1..0x10).contains(&block) {
            continue;
        }
        let mut first = sake_ordered::BTreeMap::new();
        for code in from..to {
            if code == u32::from(b'.') || code == u32::from(b'/') || char::from_u32(code).is_none() || refused.iter().any(|&(a, b)| (a..=b).contains(&code)) {
                continue;
            }
            let held = *first.entry(key(&name(code)).unwrap()).or_insert(code);
            assert_eq!((held != code).then_some(held), pairs.get(&code).copied(), "{code:04x}");
        }
    }
}

/// 綴りの違う二つの名前の記録 (`札 作る二度目の errno`) と同じ。
#[test]
fn spellings_match_the_record() {
    let pairs = [("ß", "ss"), ("ß", "ẞ"), ("ﬁ", "fi"), ("İ", "i\u{307}"), ("σ", "ς"), ("ς", "Σ"), ("k", "\u{212A}"), ("a\u{323}\u{302}", "a\u{302}\u{323}"), ("ậ", "a\u{302}\u{323}"), ("é", "E\u{301}"), ("가", "\u{1100}\u{1161}"), ("が", "か\u{3099}"), ("Ａ", "ａ"), ("\u{10400}", "\u{10428}"), ("ᾳ", "αι")];
    for (one, two) in pairs {
        assert_eq!(key(one.as_bytes()), key(two.as_bytes()), "{one} {two}");
    }
    assert_ne!(key(b"ab"), key("a\u{200D}b".as_bytes()));
}

proptest! {
    #[test]
    fn folding_twice_is_folding_once(character in any::<char>()) {
        let once: Vec<char> = fold::fold(character).collect();
        let twice: Vec<char> = once.iter().flat_map(|&folded| fold::fold(folded)).collect();
        prop_assert_eq!(twice, once);
    }

    #[test]
    fn refused_numbers_are_the_recorded_ones(code in prop_oneof![0_u32..0x4_0000, 0xE_0000_u32..0xE_1000]) {
        let recorded = recorded_refusals().iter().any(|&(a, b)| (a..=b).contains(&code));
        prop_assert!(refused::measured(code));
        prop_assert_eq!(refused::refused(code), recorded);
    }

    #[test]
    fn length_is_counted_in_sixteen_bit_units(count in 100_usize..300, character in prop_oneof![Just('a'), Just('é'), Just('あ'), Just('😀')]) {
        let text = character.to_string().repeat(count);
        prop_assert_eq!(too_long(text.as_bytes()), count.saturating_mul(character.len_utf16()) > LONGEST);
    }

    #[test]
    fn a_name_that_is_not_text_is_illegal(head in "[a-z]{0,5}", byte in 0x80_u8..0xC0) {
        let mut bytes = head.into_bytes();
        bytes.push(byte);
        prop_assert_eq!(key(&bytes), Err(Unusable::Illegal));
    }
}
