//! 規則を Windows 実機の出力と全ての行で照らす。

use super::rules::Part;
use super::{E_FAIL, E_INVALIDARG, S_FALSE, S_OK, applied_text, part_text};

/// 文字の格子の型紙の表と並べた列を持つソース。
const SHAPES_SOURCE: &str = include_str!("../../../../../../guest/urlchars.h");
/// 文字の格子の W の出力。
const CHARACTERS: &str = include_str!("../../../../../../guest/urlcharsw.golden");
/// `guest/urlchars.h` の `APPLY`。
const APPLY: u32 = 16;
/// UrlGetPart の部分 1 から 6。
const PARTS: [Part; 6] = [Part::Scheme, Part::Host, Part::User, Part::Password, Part::Port, Part::Query];

/// 列の単位。
fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// ゲストの `ask` の問い (部分の番号か、[`APPLY`] を足した旗) の答え。
fn asked(url: &[u16], ask: u32) -> Result<Vec<u16>, u32> {
    match ask.checked_sub(APPLY) {
        Some(flags) => applied_text(url, flags).ok_or(S_FALSE),
        None => part_text(url, (1..).zip(PARTS).find(|&(number, _)| number == ask).expect("部分の番号").1, false),
    }
}

/// ゲストの `add_answer` の書き方。`unit` は型紙に入れた単位。
fn shown(answer: Result<Vec<u16>, u32>, unit: Option<u16>) -> String {
    let text = match answer {
        Ok(text) => text,
        Err(error) => return format!("{error:X},"),
    };
    let escaped = unit.filter(|&unit| unit < 0x100).map(|unit| units(&format!("%{unit:02X}")));
    let mut out = format!("{S_OK},{},", text.len());
    let mut rest = text.as_slice();
    while let Some((&first, after)) = rest.split_first() {
        rest = after;
        if Some(first) == unit {
            out.push('*');
        } else if first == u16::from(b'%') && let Some(after) = escaped.as_deref().and_then(|escaped| after.strip_prefix(&escaped[1..])) {
            out.push_str("%*");
            rest = after;
        } else {
            match u8::try_from(first) {
                Ok(byte @ b' '..=b'~') => out.push(char::from(byte)),
                _ => out.push_str(&format!("{{{first:X}}}")),
            }
        }
    }
    out
}

/// 型紙の表 (名前・型紙・問い)。
fn shapes() -> Vec<(String, String, u32)> {
    let (_, table) = SHAPES_SOURCE.split_once("SHAPES[] = {\n").expect("型紙の表");
    let (table, _) = table.split_once("\n};").expect("表の終わり");
    table
        .lines()
        .map(|line| {
            let mut fields = line.trim().trim_start_matches("{\"").trim_end_matches("},").split("\", \"");
            let name = fields.next().expect("名前");
            let (pattern, ask) = fields.next().and_then(|rest| rest.split_once("\", ")).expect("型紙と問い");
            let number = |text: &str| text.trim_end_matches('u').parse::<u32>().expect("数");
            let ask = ask.strip_prefix("APPLY + ").map_or_else(|| number(ask), |flags| number(flags) | APPLY);
            (name.to_owned(), pattern.replace("\\\\", "\\"), ask)
        })
        .collect()
}

/// 型紙に単位を入れた列。
fn filled(pattern: &str, unit: u16) -> Vec<u16> {
    let mut parts = pattern.split("@@").map(|part| units(part).into_iter().map(|c| if c == u16::from(b'@') { unit } else { c }).collect::<Vec<u16>>());
    let mut url = parts.next().unwrap_or_default();
    for part in parts {
        url.push(u16::from(b'@'));
        url.extend(part);
    }
    url
}

/// 型紙に入れたどの単位の答えも、並べたパスと宛先と長い URL の答えも、Windows と同じ。
#[test]
fn the_rules_match_the_windows_characters() {
    let shapes = shapes();
    let mut swept = 0u32;
    let mut listed = 0u32;
    for line in CHARACTERS.lines() {
        if let Some((name, rest)) = line.split_once(" 0x") {
            let (_, pattern, ask) = shapes.iter().find(|(shape, _, _)| shape == name).expect("型紙の名前");
            let (range, expected) = rest.split_once('=').expect("= がある");
            let (first, last) = range.split_once("-0x").expect("範囲");
            let unit = |text: &str| u16::from_str_radix(text, 16).expect("16 進");
            for unit in unit(first)..=unit(last) {
                assert_eq!(shown(asked(&filled(pattern, unit), *ask), Some(unit)), expected, "{name} {unit:04x}");
                swept += 1;
            }
        } else if let Some(rest) = line.strip_prefix("file ") {
            let (path, expected) = rest.split_once('=').expect("= がある");
            assert_eq!(shown(asked(&units(path), APPLY + 4), None), expected, "{line}");
            listed += 1;
        } else if let Some(rest) = line.strip_prefix("name ").or_else(|| line.strip_prefix("host ")) {
            let answers: Vec<&str> = rest.rsplitn(7, ' ').collect();
            let (url, answers) = answers.split_last().expect("URL がある");
            for (which, expected) in answers.iter().rev().enumerate() {
                assert_eq!(shown(asked(&units(url), u32::try_from(which).expect("小さい") + 1), None), *expected, "{line}");
            }
            listed += 1;
        } else if let Some(rest) = line.strip_prefix("long ") {
            let mut fields = rest.split(' ');
            let length: usize = fields.next().and_then(|length| length.parse().ok()).expect("長さ");
            for field in fields {
                let (name, expected) = field.split_once(':').expect(": がある");
                let (head, ask) = match name {
                    "default" => ("", APPLY + 1),
                    "guess" => ("www.", APPLY + 2),
                    "file" => ("c:\\", APPLY + 4),
                    "escape" => ("c:\\#?", APPLY + 4),
                    "plain" => ("", 1),
                    "host" => ("http://", 2),
                    "query" => ("http://h?", 6),
                    _ => panic!("知らない欄 {name:?}"),
                };
                let mut url = units(head);
                url.resize(length, u16::from(b'a'));
                let answer = asked(&url, ask).map(|text| text.len());
                assert_eq!(answer.map(|len| format!("{S_OK},{len},{len}")), Ok(expected.to_owned()), "{line}");
            }
            listed += 1;
        } else {
            assert!(line.starts_with("urlchars: "), "{line}");
        }
    }
    assert_eq!((swept, listed > 5000), (45 * 0xFFFF, true));
}

/// 格子の欄の書き方。`empty` は空の列の答えの印 (A は `F`、W は `S`)。
fn cell(answer: Result<Vec<u16>, u32>, empty: char) -> String {
    match answer {
        Ok(text) if text.is_empty() => format!("{empty}0,"),
        Ok(text) => format!("S{},{}", text.len(), text.iter().map(|&unit| char::from(u8::try_from(unit).expect("ASCII"))).collect::<String>().replace(' ', "_")),
        Err(E_INVALIDARG) => "I200,=".to_owned(),
        Err(E_FAIL) => "E200,=".to_owned(),
        Err(S_FALSE) => "F200,=".to_owned(),
        Err(error) => panic!("格子に無い答え {error:x}"),
    }
}

/// スキーム・区切り・宛先・続きの組のどの行も、A と W の Windows と同じ。
#[test]
fn the_url_rules_match_the_windows_grid() {
    for (golden, empty) in [(include_str!("../../../../../../guest/urlgrid.golden"), 'F'), (include_str!("../../../../../../guest/urlgridw.golden"), 'S')] {
        let mut rows = 0u32;
        for line in golden.lines().filter(|line| line.starts_with('u') && line.contains('=')) {
            let (_, rest) = line.split_once('=').expect("= がある");
            let mut fields = rest.split(' ');
            let url = units(&fields.next().expect("URL がある").replace('_', " "));
            let mut kept: [Option<&str>; 6] = [None; 6];
            let mut plain: [&str; 6] = [""; 6];
            let mut flags_seen = 0u32;
            for field in fields {
                // `!87` は A の空の URL の最後のエラー (ゲストの縦断試験が照らす)。
                let field = field.split_once('!').map_or(field, |(answer, _)| answer);
                let (name, expected) = field.split_once(':').expect(": がある");
                let (kind, numbers) = name.split_at(1);
                for number in numbers.split(',') {
                    let number: usize = number.parse().expect("番号");
                    match kind {
                        "g" => plain[number - 1] = expected,
                        "k" => kept[number - 1] = Some(expected),
                        _ => {
                            assert_eq!(cell(applied_text(&url, u32::try_from(number).expect("旗")).ok_or(S_FALSE), empty), expected, "{line}");
                            flags_seen += 1;
                        }
                    }
                }
            }
            for ((part, plain), kept) in PARTS.into_iter().zip(plain).zip(kept) {
                assert_eq!(cell(part_text(&url, part, false), empty), plain, "{line}");
                assert_eq!(cell(part_text(&url, part, true), empty), kept.unwrap_or(plain), "{line}");
            }
            assert_eq!(flags_seen, 16, "{line}");
            rows += 1;
        }
        assert_eq!(rows, 825);
    }
}
