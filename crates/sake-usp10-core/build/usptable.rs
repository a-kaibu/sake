//! Windows 実機で測った usp10 の文字の種類と改行の種類の表 (guest/usptable.golden、書き方は guest/usptable.c) から、
//! `OUT_DIR/character_kinds_table.rs` を作る。
//!
//! 出力の行:
//! - chars FIRST LAST SCRIPT KIND WAY: 文字 (十六進) の範囲の、文字の種類の番号と改行の種類と向きの種類 (十進)。
//! - kind K CHAR FIRST ROW: 改行の種類 K の、並びの先頭に置いた答えの一バイトと、直後の文字の種類ごとの答えの並び (十六進)。
//! - way K CHAR PART…: 向きの種類 K の見分け: 数字の置き換えを頼んだ区切りでの、並びの文字ごとの数字の扱いと、最後の数字の種類の番号。

use sake_tablegen::debug_table;

/// 十六進の値。
fn hex<T: TryFrom<u32>>(text: &str) -> Result<T, String> {
    u32::from_str_radix(text, 16).ok().and_then(|value| T::try_from(value).ok()).ok_or_else(|| format!("十六進の値でない: {text}"))
}

/// 十進の一バイト。
fn small(text: &str) -> Result<u8, String> {
    text.parse().map_err(|_| format!("一バイトの値でない: {text}"))
}

/// 向きの種類の見分け (guest/usptable.c の `way_of` の並びの順) と、その名前。名前は Unicode の双方向の種類。
const WAYS: [([&str; 6], &str); 9] = [
    (["0", "000104", "010104", "000104", "010104", "100104"], "Silent"),
    (["0", "000104", "010104", "000106", "010104", "100104"], "Segment"),
    (["0", "000104", "010104", "000104", "000104", "100104"], "Paragraph"),
    (["0", "000104", "010104", "000106", "000104", "100104"], "Neutral"),
    (["0", "001104", "011104", "001106", "011104", "111104"], "Terminator"),
    (["0", "000104", "011104", "000106", "000104", "111104"], "Sign"),
    (["0", "000104", "011104", "000106", "000104", "100104"], "Separator"),
    (["1", "001104", "011104", "001106", "011104", "111104"], "Digit"),
    (["0", "000106", "010106", "000106", "000106", "100106"], "Letter"),
];

/// 向きの種類の見分け `parts` の名前。
fn way(parts: &[&str]) -> Result<&'static str, String> {
    WAYS.iter().find(|(known, _)| known == parts).map(|(_, name)| *name).ok_or_else(|| format!("知らない向きの種類: {parts:?}"))
}

/// 文字の範囲と改行の種類の表の Rust のソース。
///
/// # 契約
/// - 拒む: 行の形が違うか、範囲が昇順でないか、改行の種類の番号が揃わなければ `Err`
/// - 後: 範囲の表 `RANGES`・種類の数 `KINDS`・先頭の答え `LEADING`・直後の答え `FOLLOWING`
pub fn generate(golden: &str) -> Result<String, String> {
    let mut ranges: Vec<(u16, u16, u8, u8, u8)> = Vec::new();
    let mut ways: Vec<&str> = Vec::new();
    let mut leading: Vec<u8> = Vec::new();
    let mut following: Vec<Vec<u8>> = Vec::new();
    for line in golden.lines() {
        match line.split_whitespace().collect::<Vec<_>>().as_slice() {
            ["chars", first, last, script, kind, way] => {
                let range = (hex(first)?, hex(last)?, small(script)?, small(kind)?, small(way)?);
                if range.0 > range.1 || ranges.last().is_some_and(|before| before.1 >= range.0) {
                    return Err(format!("昇順でない範囲: {line}"));
                }
                ranges.push(range);
            }
            ["kind", number, _, first, row] => {
                if usize::from(small(number)?) != leading.len() {
                    return Err(format!("番号の飛んだ種類: {line}"));
                }
                leading.push(hex(first)?);
                let (pairs, rest) = row.as_bytes().as_chunks::<2>();
                if !rest.is_empty() {
                    return Err(format!("端の余る並び: {line}"));
                }
                following.push(pairs.iter().map(|pair| hex(&String::from_utf8_lossy(pair))).collect::<Result<_, _>>()?);
            }
            ["way", number, _, first, second, third, fourth, fifth, sixth] => {
                if usize::from(small(number)?) != ways.len() {
                    return Err(format!("番号の飛んだ向きの種類: {line}"));
                }
                ways.push(way(&[first, second, third, fourth, fifth, sixth])?);
            }
            _ => return Err(format!("読めない行: {line}")),
        }
    }
    let kinds = leading.len();
    if ranges.is_empty() || following.iter().any(|row| row.len() != kinds) || ranges.iter().any(|range| usize::from(range.3) >= kinds || usize::from(range.4) >= ways.len()) {
        return Err("改行の種類の数が揃わない".to_owned());
    }
    let mut out = format!("/// 改行の種類の数。\npub(super) const KINDS: usize = {kinds};\n");
    out.push_str(&debug_table("測った文字の範囲 (昇順): 最初と最後の文字、文字の種類の番号、改行の種類、向きの種類の番号。", "pub(super) static RANGES", "(u16, u16, u8, u8, u8)", &ranges));
    out.push_str("/// 向きの種類の番号ごとの、向きの種類。\npub(super) static WAYS: &[Way] = &[\n");
    for name in ways {
        out.push_str(&format!("    Way::{name},\n"));
    }
    out.push_str("];\n");
    out.push_str(&debug_table("改行の種類ごとの、並びの先頭の文字の SCRIPT_LOGATTR。", "pub(super) static LEADING", "u8", &leading));
    out.push_str(&debug_table("前の文字の改行の種類ごとの、直後の文字の種類ごとの SCRIPT_LOGATTR。", "pub(super) static FOLLOWING", "[u8; KINDS]", &following));
    Ok(out)
}
