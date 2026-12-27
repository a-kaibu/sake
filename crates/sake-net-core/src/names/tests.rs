//! 名前の確かめ方を Windows 実機の golden (guest/dnsname.golden・guest/dnsmore.golden) の全ての行と照らす。

use super::*;
use proptest::prelude::*;

/// 答えの字の並び (書き方は guest/dnsname.c)。
fn letters(name: &[u16], formats: core::ops::Range<u32>) -> String {
    formats
        .map(|format| match validated(name, format).unwrap() {
            Status::Valid => '.',
            Status::BadName => 'N',
            Status::BadUnit => 'C',
            Status::Numeric => 'D',
            Status::NonRfc => 'R',
        })
        .collect()
}

/// 字 `units` の名前を、短い順、同じ長さなら字の順に並べたもの (長さ `most` まで)。
fn grid(units: &[u16], most: usize) -> Vec<Vec<u16>> {
    let mut names = vec![Vec::new()];
    let mut shorter = names.clone();
    for _ in 0..most {
        shorter = shorter.iter().flat_map(|name: &Vec<u16>| units.iter().map(move |unit| [name.as_slice(), &[*unit]].concat())).collect();
        names.extend(shorter.iter().cloned());
    }
    names
}

/// 測った全ての名前 (長さ 4 までの格子、一つの字、長い名札と名前、SRV の名前、ASCII でない字) で、答えは Windows と同じ。
#[test]
fn names_match_the_windows_grid() {
    let mut checked = 0usize;
    let ends = grid(&[0x61, 0x5F, 0x2E], 4);
    for line in include_str!("../../../../guest/dnsname.golden").lines().chain(include_str!("../../../../guest/dnsmore.golden").lines()) {
        let Some((label, answer)) = line.rsplit_once('=') else { continue };
        let hex = |text: &str| usize::from_str_radix(text, 16).unwrap();
        let (kind, rest) = label.split_once('.').unwrap();
        let name: Vec<u16> = match kind {
            "valid" => rest.replace('s', "*").encode_utf16().collect(),
            "name" => rest.encode_utf16().collect(),
            "srv" => {
                for (tail, want) in ends.iter().zip(answer.chars()) {
                    let mut name: Vec<u16> = rest.encode_utf16().collect();
                    name.extend_from_slice(tail);
                    assert_eq!(letters(&name, 5..6), want.to_string(), "{line} の {tail:?}");
                    checked += 1;
                }
                continue;
            }
            "unit" | "far" => {
                let (first, last) = rest.split_once('-').unwrap();
                for unit in hex(first)..=hex(last) {
                    let unit = u16::try_from(unit).unwrap();
                    let (name, formats) = if kind == "unit" { (vec![0x61, unit, 0x62], 0..7) } else { (vec![unit], 0..1) };
                    assert_eq!(letters(&name, formats), answer, "{line} の {unit:x}");
                    checked += 1;
                }
                continue;
            }
            "many" | "bad" => {
                let (unit, count) = rest.split_once('.').unwrap();
                let mut name = vec![u16::try_from(hex(unit)).unwrap(); hex(count)];
                name.extend((kind == "bad").then_some(0x2A));
                name
            }
            "long" => {
                let parts: Vec<&str> = rest.split('.').collect();
                let label = |count: usize| "a".repeat(count);
                let mut labels = vec![label(hex(parts[0])); hex(parts[1])];
                labels.extend((parts[2] != "0").then(|| label(hex(parts[2]))));
                let end = if parts.len() == 4 { "." } else { "" };
                format!("{}{end}", labels.join(".")).encode_utf16().collect()
            }
            _ => continue,
        };
        assert_eq!(letters(&name, 0..7), answer, "{line}");
        checked += 1;
    }
    assert!(checked > 70_000, "確かめた答えが {checked}");
}

/// ASCII の大文字の写し。
fn upper(unit: u16) -> u16 {
    u8::try_from(unit).map_or(unit, |byte| u16::from(byte.to_ascii_uppercase()))
}

/// 比べ方を、終わりの `.` を除いた写しを作って比べる形で書いたもの。
fn compared(left: &[u16], right: &[u16]) -> Option<bool> {
    let trim = |name: &[u16], other: &[u16]| {
        let mut name: Vec<u16> = name.to_vec();
        if name.len() == other.len().wrapping_add(1) && name.last() == Some(&DOT) {
            name.pop();
        }
        name
    };
    let (one, other) = (trim(left, right), trim(right, left));
    let same = one.iter().map(|unit| upper(*unit)).eq(other.iter().map(|unit| upper(*unit)));
    let ascii = one.iter().chain(&other).all(|unit| *unit < 0x80);
    (same || ascii).then_some(same)
}

/// 確かめ方の名前 (書式 0) を、文字列を `.` で切って、長さ、名札、字の順に見る形で書いたもの。
fn checked(name: &str) -> Status {
    let inner = name.strip_suffix('.').unwrap_or(name);
    let labels: Vec<&str> = inner.split('.').collect();
    if name != "." && (inner.len() > 253 || labels.iter().any(|label| label.is_empty() || label.len() > 63)) {
        return Status::BadName;
    }
    let odd = |letter: char| letter.is_ascii() && !letter.is_ascii_alphanumeric() && letter != '-' && letter != '_' && letter != '.';
    if name != "." && inner.chars().any(odd) {
        Status::BadUnit
    } else if inner.contains('_') {
        Status::NonRfc
    } else {
        Status::Valid
    }
}

/// どれかの答え。
fn status() -> impl Strategy<Value = Status> {
    prop_oneof![Just(Status::Valid), Just(Status::NonRfc), Just(Status::BadUnit), Just(Status::Numeric), Just(Status::BadName)]
}

/// 短い字の列 (同じ名前になりやすい字だけ)。
fn units() -> impl Strategy<Value = Vec<u16>> {
    let unit = prop_oneof![Just(0x61u16), Just(0x41), Just(0x62), Just(DOT), Just(0xE9)];
    proptest::collection::vec(unit, 0..6)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn comparing_agrees_with_a_model(left in units(), right in units()) {
        prop_assert_eq!(same_name(&left, &right, upper), compared(&left, &right));
    }

    #[test]
    fn names_agree_with_a_model(name in "(([a-zA-Z0-9_é𠮷 \\-]{0,4}|[a-z]{62,65}|é{31,33}|𠮷{15,17})\\.?){0,6}") {
        let units: Vec<u16> = name.encode_utf16().collect();
        prop_assert_eq!(validated(&units, 0), Some(checked(&name)));
        prop_assert_eq!(validated(&units, 2), validated(&units, 0));
    }

    /// 番号は答えごとに違い、0 は正しい名前だけ。
    #[test]
    fn each_status_has_its_own_code(left in status(), right in status()) {
        prop_assert_eq!(left.code() == right.code(), left == right);
        prop_assert_eq!(left.code() == 0, left == Status::Valid);
    }
}

proptest! {
    #[test]
    fn narrow_names_mark_non_ascii(name in "[a-z1_.é]{0,12}", format in 0u32..7) {
        let units: Vec<u16> = name.encode_utf16().collect();
        let wide = validated(&units, format);
        let narrow = validated_narrow(&units, format);
        let marked = wide == Some(Status::Valid) && format != 6 && !name.is_ascii();
        prop_assert_eq!(narrow, if marked { Some(Status::NonRfc) } else { wide });
    }
}
