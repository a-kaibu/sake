//! AnalyzeBidi の分類と括弧の組の表 (src/analysis/bidi/) を、Unicode の BidiClass.txt (DerivedBidiClass.txt) と BidiBrackets.txt から作る。
//!
//! Windows の DirectWrite は割り当ての無い字を L とする (全ての字を測った docs/measured/dwrite.md) ので、`@missing` の行は使わず、書かれた
//! 範囲だけを表にする。表に無い字は L。

use sake_tablegen::table;

use crate::ucd;

/// Unicode の分類の名前と、列挙子。
const CLASSES: [(&str, &str); 23] = [
    ("L", "L"), ("R", "R"), ("AL", "Al"), ("EN", "En"), ("ES", "Es"), ("ET", "Et"), ("AN", "An"), ("CS", "Cs"), ("NSM", "Nsm"), ("BN", "Bn"),
    ("B", "B"), ("S", "S"), ("WS", "Ws"), ("ON", "On"), ("LRE", "Lre"), ("RLE", "Rle"), ("LRO", "Lro"), ("RLO", "Rlo"), ("PDF", "Pdf"),
    // Windows の DirectWrite は書式の分離 (isolate) の字を BN とする。
    ("LRI", "Bn"), ("RLI", "Bn"), ("FSI", "Bn"), ("PDI", "Bn"),
];

/// BidiClass.txt の中身 `source` の、L でない範囲の表の Rust のソース。
///
/// # Errors
/// [`ucd::ranges`] の読めない行か、知らない分類。
pub fn classes(source: &str) -> Result<String, String> {
    let mut listed = ucd::ranges(source)?.into_iter().collect::<Vec<_>>();
    listed.sort_unstable_by_key(|(first, _, _)| *first);
    let mut ranges: Vec<(u32, u32, &str)> = Vec::new();
    for (first, last, class) in listed {
        let (_, class) = CLASSES.iter().find(|(name, _)| *name == class).ok_or_else(|| format!("知らない分類: {class}"))?;
        if *class == "L" {
            continue;
        }
        match ranges.last_mut() {
            Some((_, end, known)) if known == class && end.checked_add(1) == Some(first) => *end = last,
            Some(_) | None => ranges.push((first, last, class)),
        }
    }
    let rows: Vec<String> = ranges.iter().map(|(first, last, class)| format!("({first:#x}, {last:#x}, Class::{class})")).collect();
    Ok(table("双方向の分類の、文字の順の範囲 (初め、終わり、分類)。無い文字は L。", "static CLASSES", "(u32, u32, Class)", &rows))
}

/// `XXXX; YYYY; o` の一行を (括弧、対の括弧、開くか) にする。
fn bracket(line: &str) -> Option<(u32, u32, bool)> {
    let mut parts = line.split(';').map(str::trim);
    let (own, other, kind) = (parts.next()?, parts.next()?, parts.next()?);
    let opens = match kind {
        "o" => true,
        "c" => false,
        _ => return None,
    };
    Some((u32::from_str_radix(own, 16).ok()?, u32::from_str_radix(other, 16).ok()?, opens))
}

/// BidiBrackets.txt の中身 `source` の、括弧の表の Rust のソース。
///
/// # Errors
/// 読めない行か、文字の順でない。
pub fn brackets(source: &str) -> Result<String, String> {
    let mut rows = Vec::new();
    let mut before = None;
    for line in source.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let (own, other, opens) = bracket(line).ok_or_else(|| format!("読めない行: {line}"))?;
        if before >= Some(own) {
            return Err(format!("文字の順でない: {own:x}"));
        }
        before = Some(own);
        rows.push(format!("({own:#x}, {other:#x}, {opens})"));
    }
    Ok(table("括弧の、文字の順の組 (括弧、対の括弧、開くか)。", "static BRACKETS", "(u32, u32, bool)", &rows))
}
