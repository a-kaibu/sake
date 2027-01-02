//! AnalyzeNumberSubstitution の表 (src/analysis/numbers/rules.rs) を、地域ごとの置き換えを測った出力 (guest/dwnuml.golden) と、Unicode の
//! 一般分類 (guest/ucd/GeneralCategory.txt) と用字系 (guest/ucd/Scripts.txt) から作る。

use sake_tablegen::table;

use crate::ucd;

/// 文脈の用字系の列挙子と、LETTERS (guest/dwnuml.c) の字の位と、Unicode の用字系の名前。
const SCRIPTS: [(&str, u32, [&str; 2]); 18] = [
    ("Arabic", 5, ["Arabic", "Syriac"]),
    ("Devanagari", 9, ["Devanagari", "Devanagari"]),
    ("Bengali", 10, ["Bengali", "Bengali"]),
    ("Gurmukhi", 11, ["Gurmukhi", "Gurmukhi"]),
    ("Gujarati", 12, ["Gujarati", "Gujarati"]),
    ("Oriya", 13, ["Oriya", "Oriya"]),
    ("Tamil", 14, ["Tamil", "Tamil"]),
    ("Telugu", 15, ["Telugu", "Telugu"]),
    ("Kannada", 16, ["Kannada", "Kannada"]),
    ("Malayalam", 17, ["Malayalam", "Malayalam"]),
    ("Thai", 19, ["Thai", "Thai"]),
    ("Lao", 20, ["Lao", "Lao"]),
    ("Tibetan", 21, ["Tibetan", "Tibetan"]),
    ("Myanmar", 22, ["Myanmar", "Myanmar"]),
    ("Khmer", 23, ["Khmer", "Khmer"]),
    ("Mongolian", 24, ["Mongolian", "Mongolian"]),
    ("Han", 26, ["Han", "Han"]),
    ("Nko", 7, ["Nko", "Nko"]),
];

/// 全ての数字が置き換わる印。
const ALL: u32 = 0x7FFF_FFFF;

/// 印の並び `mask` の置き換え方。
fn digits(mask: u32) -> Result<String, String> {
    if mask == 0 {
        return Ok("Digits::Keep".to_owned());
    }
    if mask == ALL {
        return Ok("Digits::All".to_owned());
    }
    // 初めの数字はいつも置き換わるか (アラビア文字の他)、右から左の段落だけで置き換わる (アラビア文字)。
    let mut found = SCRIPTS.iter().filter(|(_, bit, _)| mask & (1 << bit) != 0);
    let script = match (found.next(), found.next()) {
        (None, _) => "Unlettered",
        (Some((script, _, _)), None) => script,
        (Some(_), Some(_)) => return Err(format!("二つの用字系の印: {mask:08x}")),
    };
    if (script == "Arabic") == (mask & 1 != 0) {
        return Err(format!("初めの向きの合わない印: {mask:08x}"));
    }
    Ok(format!("Digits::Context(Script::{script})"))
}

/// 地域の名前を、小文字と `-` にする。
fn folded(name: &str) -> String {
    name.to_ascii_lowercase().replace('_', "-")
}

/// guest/dwnuml.golden の中身 `source` の、地域の順の表の Rust のソース。
///
/// # Errors
/// 読めない行か、知らない印の並びか、同じ地域の行。
pub fn locales(source: &str) -> Result<String, String> {
    let mut rows = Vec::new();
    for line in source.lines().filter_map(|line| line.strip_prefix("L ")) {
        let mut fields = line.split(' ');
        let name = folded(fields.next().ok_or_else(|| format!("名前の無い行: {line}"))?);
        let methods = fields.map(|field| u32::from_str_radix(field, 16).map_err(|error| format!("{line}: {error}")).and_then(digits)).collect::<Result<Vec<_>, _>>()?;
        if methods.len() != 4 {
            return Err(format!("方法の数が違う行: {line}"));
        }
        rows.push((name, methods.join(", ")));
    }
    rows.sort();
    if rows.windows(2).any(|pair| matches!(pair, [left, right] if left.0 == right.0)) {
        return Err("同じ地域の行がある".to_owned());
    }
    let rows: Vec<String> = rows.iter().map(|(name, methods)| format!("({name:?}, [{methods}])")).collect();
    Ok(table("地域の名前の順の、方法 0・1・3・4 の置き換え方。", "static LOCALES", "(&str, [Digits; 4])", &rows))
}

/// GeneralCategory.txt の中身 `categories` と Scripts.txt の中身 `scripts` の、強い字 (用字系が共通でも結合でもない字) の表の Rust のソース。
///
/// # Errors
/// [`ucd::ranges`] の読めない行。
pub fn strong(categories: &str, scripts: &str) -> Result<String, String> {
    let mut letters = ucd::ranges(categories)?.into_iter().filter(|(_, _, category)| category.starts_with('L')).collect::<Vec<_>>();
    letters.sort_unstable_by_key(|(first, _, _)| *first);
    let mut named = ucd::ranges(scripts)?;
    named.sort_unstable_by_key(|(first, _, _)| *first);
    let mut ranges: Vec<(u32, u32, &str)> = Vec::new();
    for (first, last, _) in letters {
        let mut next = named.partition_point(|(_, end, _)| *end < first);
        while let Some((start, end, script)) = named.get(next).copied().filter(|(start, _, _)| *start <= last) {
            if !matches!(script, "Common" | "Inherited") {
                let known = SCRIPTS.iter().find(|(_, _, names)| names.contains(&script)).map_or("Unlettered", |(known, _, _)| known);
                ucd::join(&mut ranges, (first.max(start), last.min(end), known));
            }
            next = next.saturating_add(1);
        }
    }
    let rows: Vec<String> = ranges.iter().map(|(first, last, script)| format!("({first:#x}, {last:#x}, Script::{script})")).collect();
    Ok(table("文脈を決める字の、文字の順の範囲 (初め、終わり、用字系)。無い字は文脈を変えない。", "static STRONG", "(u32, u32, Script)", &rows))
}
