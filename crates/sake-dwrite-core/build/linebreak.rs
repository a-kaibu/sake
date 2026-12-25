//! 行分割の分類の表 (crates/sake-dwrite-core/src/breaks.rs) を、Unicode の LineBreak.txt (guest/ucd/LineBreak.txt) から作る。
//!
//! Windows の DirectWrite が同じに扱う分類 (全ての文字を測った docs/measured/dwrite.md) は、ここで一つにまとめる: 曖昧な文字・ブラーフミー系の
//! 字母・複雑な文脈の文字・ヘブライ文字・表に無い文字は AL、小書きの仮名は NS、ハングルの音節と絵文字の基底は ID、絵文字の修飾と異体字の
//! 結合は CM、ZWJ は GL。

use sake_tablegen::table;
use crate::ucd;

/// LineBreak.txt の分類の名前と、まとめた分類の列挙子。
const CLASSES: [(&str, &str); 48] = [
    ("AI", "Al"), ("AK", "Al"), ("AL", "Al"), ("AP", "Al"), ("AS", "Al"), ("HL", "Al"), ("SA", "Al"), ("SG", "Al"), ("XX", "Al"),
    ("B2", "B2"), ("BA", "Ba"), ("BB", "Bb"), ("BK", "Bk"), ("CB", "Cb"), ("CJ", "Ns"), ("CL", "Cl"), ("CM", "Cm"), ("CP", "Cp"),
    ("CR", "Cr"), ("EB", "Id"), ("EM", "Cm"), ("EX", "Ex"), ("GL", "Gl"), ("H2", "Id"), ("H3", "Id"), ("HY", "Hy"), ("ID", "Id"),
    ("IN", "In"), ("IS", "Is"), ("JL", "Jl"), ("JT", "Jt"), ("JV", "Jv"), ("LF", "Lf"), ("NL", "Nl"), ("NS", "Ns"), ("NU", "Nu"),
    ("OP", "Op"), ("PO", "Po"), ("PR", "Pr"), ("QU", "Qu"), ("RI", "Ri"), ("SP", "Sp"), ("SY", "Sy"), ("VF", "Cm"), ("VI", "Cm"),
    ("WJ", "Wj"), ("ZW", "Zw"), ("ZWJ", "Gl"),
];

/// Windows 実機 (docs/measured/dwrite.md) で、LineBreak.txt に無いのに AL でない文字。BMP の終わりの二つの非文字は U+2060 と同じに振る舞う。
const MEASURED: (u32, u32, &str) = (0xFFFE, 0xFFFF, "Wj");

/// LineBreak.txt の中身 `source` の、AL でない範囲の表の Rust のソース。
///
/// # Errors
/// [`ucd::ranges`] の読めない行か、知らない分類か、文字の順でない。
pub fn generate(source: &str) -> Result<String, String> {
    let mut ranges: Vec<(u32, u32, &str)> = Vec::new();
    for (first, last, class) in ucd::ranges(source)? {
        let (_, class) = CLASSES.iter().find(|(name, _)| *name == class).ok_or_else(|| format!("知らない分類: {class}"))?;
        if ranges.last().is_some_and(|(_, before, _)| *before >= first) {
            return Err(format!("文字の順でない: {first:x}"));
        }
        if *class == "Al" {
            continue;
        }
        match ranges.last_mut() {
            Some((_, end, known)) if known == class && end.checked_add(1) == Some(first) => *end = last,
            Some(_) | None => ranges.push((first, last, class)),
        }
    }
    if ranges.is_empty() {
        return Err("範囲が無い".to_owned());
    }
    let place = ranges.partition_point(|(first, _, _)| *first < MEASURED.0);
    ranges.insert(place, MEASURED);
    let rows: Vec<String> = ranges.iter().map(|(first, last, class)| format!("({first:#x}, {last:#x}, Class::{class})")).collect();
    Ok(table("行分割の分類の、文字の順の範囲 (初め、終わり、分類)。無い文字は AL。", "static CLASSES", "(u32, u32, Class)", &rows))
}
