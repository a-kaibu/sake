//! 住所の文字列の規則を Windows 実機の格子 (guest/netaddr.golden) の全ての行と照らす。

use super::*;
use proptest::prelude::*;

/// 格子の字の書き方 (空白は `_`、`%<16 進 2 桁>`) を戻す。
fn decode(text: &str) -> Vec<u8> {
    let mut units = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((&unit, after)) = rest.split_first() {
        rest = after;
        units.push(match unit {
            b'_' => b' ',
            b'%' => {
                let (digits, after) = rest.split_at(2);
                rest = after;
                u8::from_str_radix(core::str::from_utf8(digits).unwrap(), 16).unwrap()
            }
            other => other,
        });
    }
    units
}

/// 格子 (`g`) と手で選んだ文字列 (`e`) の全ての行で、規則は Windows の答えと同じ。続く空白の一覧も同じ。
#[test]
fn addresses_match_the_windows_grid() {
    let golden = include_str!("../../../../guest/netaddr.golden");
    let mut grid = 0usize;
    let mut chosen = 0usize;
    for line in golden.lines() {
        let Some((label, rest)) = line.split_once('=') else { continue };
        let Some(number) = label.strip_prefix(['g', 'e']) else { continue };
        if number.parse::<u32>().is_err() {
            continue;
        }
        let (text, answer) = rest.rsplit_once(' ').unwrap();
        let expected = u32::from_str_radix(answer, 16).unwrap();
        assert_eq!(parsed(&decode(text)).map_or(u32::MAX, u32::swap_bytes), expected, "{line}");
        if label.starts_with('g') { grid += 1 } else { chosen += 1 }
    }
    assert_eq!(grid, 2801, "長さ 0 から 4 の 7 つの字の全ての文字列");
    assert!(chosen > 70, "手で選んだ文字列の行が {chosen}");
    let measured = golden.lines().find_map(|line| line.strip_prefix("space.after=")).unwrap();
    let measured: Vec<u8> = measured.split_whitespace().map(|unit| u8::from_str_radix(unit, 16).unwrap()).collect();
    let after: Vec<u8> = (1..=u8::MAX).filter(|unit| parsed(&[b"1.2.3.4".as_slice(), &[*unit]].concat()) == Some(0x0102_0304)).collect();
    assert_eq!(after, measured);
}

/// 四つの位置のそれぞれで、全てのバイトの書いた文字列は元の住所に読み戻せる。
#[test]
fn every_octet_reads_back() {
    for at in 0..4 {
        for octet in 0..=u8::MAX {
            let mut bytes = [10, 200, 0, 99];
            bytes[at] = octet;
            let text = dotted(u32::from_le_bytes(bytes));
            let (end, text) = text.split_last().unwrap();
            assert_eq!(*end, 0);
            assert!(text.len() <= 15);
            assert_eq!(parsed(text), Some(u32::from_be_bytes(bytes)));
        }
    }
}

/// 住所の読み方を、文字列を空白と `.` で切ってから部品ごとに読む、遅くて明らかな形で書いたもの。
fn model(text: &[u8]) -> Option<u32> {
    if text == b" " {
        return Some(0);
    }
    let end = text.iter().position(|unit| *unit == b' ' || (9..=13).contains(unit)).unwrap_or(text.len());
    let parts: Vec<&[u8]> = text[..end].split(|unit| *unit == b'.').collect();
    if parts.len() > 4 {
        return None;
    }
    let mut values = Vec::new();
    for part in &parts {
        let text = core::str::from_utf8(part).ok()?;
        let (base, digits) = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
            Some(rest) => (16u128, rest),
            None if text.len() > 1 && text.starts_with('0') && text.as_bytes()[1].is_ascii_digit() => (8, &text[1..]),
            None => (10, text),
        };
        if digits.is_empty() {
            return None;
        }
        let mut value = 0u128;
        for digit in digits.chars() {
            let digit = u128::from(digit.to_digit(u32::try_from(base).ok()?)?);
            let next = value.wrapping_mul(base).wrapping_add(digit) % 0x1_0000_0000;
            if next < value {
                return None;
            }
            value = next;
        }
        values.push(value);
    }
    // 最後でない部品は一バイトずつ上から、最後の部品は残りのバイトを全て持つ。
    let (last, heads) = values.split_last()?;
    let mut address = 0u128;
    let mut room = 0x1_0000_0000u128;
    for value in heads {
        if *value > 255 {
            return None;
        }
        room /= 256;
        address = address.wrapping_add(value.wrapping_mul(room));
    }
    (*last < room).then(|| u32::try_from(address.wrapping_add(*last)).unwrap())
}

/// 住所らしい文字列: 部品と区切りと後ろを並べる。
fn texts() -> impl Strategy<Value = Vec<u8>> {
    let part = "(0x|0X|0)?[0-9a-fA-F]{0,11}|[0-9]{1,3}|0x[0-9a-f]{8,10}|[g ]?";
    let parts = proptest::collection::vec(part, 1..6);
    (parts, "[ \t\n\r.x]?[0-9a-z .]{0,3}").prop_map(|(parts, tail)| format!("{}{tail}", parts.join(".")).into_bytes())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn reading_agrees_with_a_model(text in prop_oneof![texts(), proptest::collection::vec(any::<u8>(), 0..12)]) {
        prop_assert_eq!(parsed(&text), model(&text));
    }

    #[test]
    fn every_address_reads_back(address in any::<u32>()) {
        let text = dotted(address);
        let (end, text) = text.split_last().unwrap();
        prop_assert_eq!(*end, 0);
        prop_assert_eq!(parsed(text), Some(address.swap_bytes()));
    }

    #[test]
    fn the_short_swap_exchanges_the_low_bytes(value in any::<u32>()) {
        let low = u16::try_from(value & 0xFFFF).unwrap();
        prop_assert_eq!(swapped_short(value), u32::from(low.swap_bytes()));
    }
}
