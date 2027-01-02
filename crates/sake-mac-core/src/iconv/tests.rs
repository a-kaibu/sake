use proptest::prelude::*;

use super::compose::{Adjacent, compose};
use super::decode::{Read, first};
use super::{Converted, Fault, convert};

/// macOS が合成する組の記録 (`pair 前 後 戻り値 errno: 書いたバイト`)。
const RECORD: &str = include_str!("../../../../guest/mac/golden/iconvpairs.txt");

/// 記録の、合成した組とその文字。
fn recorded() -> Vec<(u32, u32, u32)> {
    let number = |text: &str| u32::from_str_radix(text, 16).unwrap();
    RECORD
        .lines()
        .filter_map(|line| line.strip_prefix("pair "))
        .filter_map(|line| {
            let (head, bytes) = line.split_once(':')?;
            let mut words = head.split(' ');
            let (a, b) = (number(words.next()?), number(words.next()?));
            let bytes: Vec<u8> = bytes.split_whitespace().map(|byte| u8::from_str_radix(byte, 16).unwrap()).collect();
            let made = String::from_utf8(bytes).unwrap().chars().next().map(u32::from);
            (words.next() == Some("0")).then(|| (a, b, made.unwrap()))
        })
        .collect()
}

/// ハングルを除く組は記録の通りで、ハングルの音節は全部 (11172) 作れる。
#[test]
fn composes_what_macos_composes() {
    let pairs = recorded();
    assert_eq!(pairs.len(), 917);
    for &(a, b, made) in &pairs {
        assert_eq!(compose(Adjacent { first: a, second: b }), Some(made), "{a:04x} {b:04x}");
    }
    assert!(RECORD.ends_with("syllables 11172\n"));
    let syllables = (0x1100..0x1113).flat_map(|a| (0x1161..0x1176).map(move |b| (a, b))).chain((0xAC00..0xD7A4).step_by(28).flat_map(|a| (0x11A8..0x11C3).map(move |b| (a, b))));
    assert_eq!(syllables.filter(|&(first, second)| compose(Adjacent { first, second }).is_some()).count(), 11_172);
}

proptest! {
    #[test]
    fn faults_have_the_numbers_of_macos(at in 0_usize..4) {
        let faults = [Fault::TooBig, Fault::Invalid, Fault::Illegal, Fault::Unmeasured];
        let numbers = [Some(7), Some(22), Some(92), None];
        prop_assert_eq!(faults.get(at).map(|fault| fault.errno()), numbers.get(at).copied());
    }

    /// 記録に無い組は (ハングルを除き) 合成しない。
    #[test]
    fn nothing_else_composes(a in 0_u32..0x1_0000, b in prop_oneof![0x300_u32..0x370, 0x900_u32..0x1200, 0_u32..0x1_0000]) {
        prop_assume!(!(0x1100..0x1113).contains(&a) && !(0xAC00..0xD7A4).contains(&a));
        let known = recorded().iter().find(|(x, y, _)| (*x, *y) == (a, b)).map(|pair| pair.2);
        prop_assert_eq!(compose(Adjacent { first: a, second: b }), known);
    }

    #[test]
    fn decoding_agrees_with_the_standard_library(character in any::<char>(), tail in proptest::collection::vec(any::<u8>(), 0..4)) {
        prop_assume!(character != '\u{FFFE}' && character != '\u{FFFF}');
        let mut input = character.to_string().into_bytes();
        let length = input.len();
        input.extend(tail);
        prop_assert_eq!(first(&input), Ok(Read { code: u32::from(character), length }));
    }

    /// 合成の相手の無い文字 (英数字とかな) の列は、場所に入る所までそのまま移る。
    #[test]
    fn conversion_matches_a_model(characters in proptest::collection::vec(prop_oneof![proptest::char::range('a', 'z'), proptest::char::range('ぁ', 'ん')], 0..20), room in 0_u64..70) {
        let input = characters.iter().collect::<String>().into_bytes();
        let mut model = String::new();
        for character in &characters {
            if u64::try_from(model.len().saturating_add(character.len_utf8())).unwrap() > room {
                break;
            }
            model.push(*character);
        }
        let fault = (model.len() < input.len()).then_some(Fault::TooBig);
        prop_assert_eq!(convert(&input, room), Converted { used: model.len(), written: model.into_bytes(), fault });
    }
}
