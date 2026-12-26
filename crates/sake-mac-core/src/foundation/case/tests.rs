//! 本物の macOS 26 の `uppercaseString` と `lowercaseString` の記録と比べる。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{lowercase, uppercase};

/// `guest/mac/strings.m` を実機で動かした記録 (kikizake の `mac/objc/golden/` の写し)。
const RECORDED: &str = include_str!("../../../../../guest/mac/golden/strings.stdout");

/// 16 進の並び。
fn units<'a>(words: impl Iterator<Item = &'a str>) -> Vec<u16> {
    words.map(|word| u16::from_str_radix(word, 16).unwrap()).collect()
}

/// `name` の行の、長さと `UTF8String` の後の UTF-16。
fn line(name: &str) -> Vec<u16> {
    let line = RECORDED.lines().find(|line| line.split(' ').next() == Some(name)).unwrap();
    units(line.rsplit_once(']').unwrap().1.split_whitespace())
}

/// 全ての符号位置の一文字: 記録にある符号位置は記録の並びに、無い符号位置は自分のままになる。
#[test]
fn every_code_point_maps_as_on_macos() {
    let mut tables = [BTreeMap::new(), BTreeMap::new()];
    for line in RECORDED.lines() {
        let mut words = line.split(' ');
        let table = match words.next() {
            Some("U") => 0,
            Some("L") => 1,
            _ => continue,
        };
        let code = u32::from_str_radix(words.next().unwrap(), 16).unwrap();
        tables.get_mut(table).unwrap().insert(code, units(words));
    }
    for character in (0..=u32::from(char::MAX)).filter_map(char::from_u32) {
        let one = character.encode_utf16(&mut [0; 2]).to_vec();
        let maps: [fn(&[u16]) -> Vec<u16>; 2] = [uppercase, lowercase];
        for (table, map) in tables.iter().zip(maps) {
            let expected = table.get(&u32::from(character)).unwrap_or(&one);
            assert_eq!(&map(&one), expected, "{:x}", u32::from(character));
        }
    }
}

/// 記録の `sigma-番号` の行の元の文字列 (`guest/mac/strings.m` の定数の文字列)。
const SIGMAS: [&str; 42] = [
    "ΑΣ'",
    "ΑΣ' ",
    "ΑΣ'1",
    "ΑΣ''Α",
    "'Σ",
    "''Σ",
    "1'Σ",
    "Α'1Σ",
    "Α1'Σ",
    "Σ'",
    "' Σ",
    "ΑΣ\u{307} ",
    "İ\u{307}Σ",
    "ΑΣİ",
    "ΣΣ",
    "ΣΣΣ",
    "Σ'Σ",
    "ΑΣ 'Α",
    "𐐀'Σ",
    "Α\u{301}Σ\u{301}Α",
    "İ'Σ",
    "İİΣ",
    "İ'İΣ",
    "1İ\u{307}Σ",
    "ΑİΑΣ",
    "İ 'Σ",
    "ΑΣ'İ",
    "'ΣΑ",
    "'Σ'",
    "İΣ",
    "ΑİΣ",
    "1İΣ",
    "İΣ ",
    "İΣΑ",
    "İİΣ ",
    "İ\u{307}İΣ",
    "İAB",
    "İİAB",
    "AİΣB",
    "İΣΣ",
    "İİİΣ",
    "ßİΣ",
];

/// 文の中の対応: 長さの変わる文字と、語末のシグマの前後。
#[test]
fn sentences_map_as_on_macos() {
    assert_eq!(uppercase(&line("wide")), line("wide-upper"));
    assert_eq!(lowercase(&line("wide")), line("wide-lower"));
    // `@"Σ ΣΑ ΑΣ ΑΣ. ΑΣΑ Α'Σ ΑΣ'Α"`
    let sigma: Vec<u16> = "Σ ΣΑ ΑΣ ΑΣ. ΑΣΑ Α'Σ ΑΣ'Α".encode_utf16().collect();
    assert_eq!(lowercase(&sigma), line("sigma"));
    for (number, text) in SIGMAS.iter().enumerate() {
        let units: Vec<u16> = text.encode_utf16().collect();
        assert_eq!(lowercase(&units), line(&format!("sigma-{number}")), "{number} {text}");
    }
}

/// 全ての符号位置 `c` を、`cΣ`・`ΑcΣ`・`ΑΣcΑ`・`1cΣ` の Σ の周りに置く。記録の `S` の行は、ς になった組の集まり。
///
/// U+130 は除く: この行を作った `initWithCharacters:` の文字列では `İ` の直後の Σ が定数の文字列 (`sigma-29`) と違う。
#[test]
fn the_sigma_sees_every_code_point_as_on_macos() {
    let mut rows = 0_usize;
    for row in RECORDED.lines().filter(|line| line.starts_with("S ")) {
        let words: Vec<&str> = row.split(' ').collect();
        let [first, last] = [1, 2].map(|at| u32::from_str_radix(words.get(at).unwrap(), 16).unwrap());
        let recorded: u8 = words.get(3).unwrap().parse().unwrap();
        for character in (first..=last).filter_map(char::from_u32).filter(|character| *character != 'İ') {
            let one = character.encode_utf16(&mut [0; 2]).to_vec();
            let contexts: [(&[u16], &[u16]); 4] = [(&[], &[0x3A3]), (&[0x391], &[0x3A3]), (&[0x391, 0x3A3], &[0x391]), (&[0x31], &[0x3A3])];
            let mut bits = 0_u8;
            for (number, (head, tail)) in contexts.iter().enumerate() {
                let lowered = lowercase(&[*head, &one, *tail].concat());
                let at = if number == 2 { 1 } else { lowered.len().checked_sub(1).unwrap() };
                if lowered.get(at) == Some(&0x3C2) {
                    bits |= 1 << number;
                }
            }
            assert_eq!(bits, recorded, "{:x}", u32::from(character));
        }
        rows = rows.saturating_add(1);
    }
    assert!(rows > 0);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 対にならないサロゲートは、その前後を別々に移したものの間に残る。
    #[test]
    fn a_lone_surrogate_stays(before in "\\PC{0,6}", after in "\\PC{0,6}", lone in 0xD800_u16..0xDC00) {
        let (left, right): (Vec<u16>, Vec<u16>) = (before.encode_utf16().collect(), after.encode_utf16().collect());
        let whole = [left.as_slice(), &[lone], &right].concat();
        prop_assert_eq!(uppercase(&whole), [uppercase(&left), vec![lone], uppercase(&right)].concat());
        prop_assert_eq!(lowercase(&whole), [lowercase(&left), vec![lone], lowercase(&right)].concat());
    }
}
