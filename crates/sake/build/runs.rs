//! GDI+ の行を区切る文字の種類の表を、Windows 実機の出力 (guest/gdiprun.golden) から作る。
//!
//! 出力の行 (書き方は guest/gdiprun.c):
//! - `kind` 字 組: 種類の代わりの字が、全ての種類の代わりの字と続くか (`/` か `.`)。
//! - `same` 初め 終わり 種類の番号 と、両端の、その種類の字と続くかと別の種類の字と続くか: 同じ種類の字の範囲。
//!
//! 代わりの字が別の種類と続くか、範囲の両端がその種類の答えと違うか、範囲が順に並んでいなければ、ビルドを失敗させる。

use crate::emit::Lines;

/// 種類の名前 (guest/gdiprun.c の KINDS の順)。
const NAMES: [&str; 22] = [
    "Latin", "Greek", "Cyrillic", "Armenian", "Georgian", "Ogham", "Runic", "Hiragana", "Katakana", "Ideograph", "Wide", "Bopomofo", "Hangul", "Yi", "Private", "VoicedMark", "Dash", "EnDash",
    "EnSpace", "EmSpace", "ThinSpace", "WideSpace",
];
/// どの種類の字とも続く字の範囲の、種類の番号。
const NEUTRAL: usize = NAMES.len();

/// 字の範囲。種類の無い範囲は、どの種類の字とも続く。
struct Range {
    first: u16,
    last: u16,
    kind: Option<&'static str>,
}

fn number<T: std::str::FromStr>(text: &str) -> Result<T, String> {
    text.parse().map_err(|_| format!("数でない: {text}"))
}

/// `at` 番目の種類だけと続く答えか。
fn alone(marks: &str, at: usize) -> bool {
    marks.len() == NAMES.len() && marks.chars().enumerate().all(|(place, mark)| mark == if place == at { '/' } else { '.' })
}

/// 範囲の行の、種類の番号 `at` の種類。両端の答え `ends` がその種類のものでなければ失敗。
fn kind_of(at: usize, ends: [&str; 2], line: &str) -> Result<Option<&'static str>, String> {
    let told = if at == NEUTRAL { "//" } else { "/." };
    if ends != [told; 2] {
        return Err(format!("種類の答えと違う両端: {line}"));
    }
    match NAMES.get(at) {
        Some(name) => Ok(Some(name)),
        None if at == NEUTRAL => Ok(None),
        None => Err(format!("知らない種類: {line}")),
    }
}

/// 出力 `golden` から、範囲の表の Rust を作る。
///
/// # Errors
/// 行の形が違うか、確かめる事実に合わなければ、その説明。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut kinds = 0_usize;
    let mut ranges: Vec<Range> = Vec::new();
    for line in golden.lines() {
        match *line.split(' ').collect::<Vec<_>>().as_slice() {
            ["kind", _, marks] => {
                if !alone(marks, kinds) {
                    return Err(format!("他の種類と続く種類: {line}"));
                }
                kinds = kinds.saturating_add(1);
            }
            ["same", first, last, at, one, other] => {
                let range = Range { first: number(first)?, last: number(last)?, kind: kind_of(number(at)?, [one, other], line)? };
                if range.last < range.first || ranges.last().is_some_and(|before| range.first <= before.last) {
                    return Err(format!("順に並んでいない範囲: {line}"));
                }
                ranges.push(range);
            }
            _ => return Err(format!("知らない行: {line}")),
        }
    }
    if kinds != NAMES.len() {
        return Err("種類の数が違う".to_owned());
    }
    let mut out = String::new();
    out.line(format_args!("/// 測った字の範囲 (字の順)。"));
    out.line(format_args!("static RANGES: [Range; {}] = [", ranges.len()));
    for Range { first, last, kind } in &ranges {
        let kind = match kind {
            Some(name) => format!("Script::Of(Kind::{name})"),
            None => "Script::Neutral".to_owned(),
        };
        out.line(format_args!("    Range {{ first: {first:#06x}, last: {last:#06x}, script: {kind} }},"));
    }
    out.line(format_args!("];"));
    Ok(out)
}
