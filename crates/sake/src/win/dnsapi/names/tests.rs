//! 名前の確かめ方を Windows 実機の golden (guest/dnsname.golden・guest/dnsmore.golden) の全ての行と照らす。

use super::{Status, validated};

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
    for line in include_str!("../../../../../../guest/dnsname.golden").lines().chain(include_str!("../../../../../../guest/dnsmore.golden").lines()) {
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
