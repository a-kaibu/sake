//! AnalyzeScript の用字系の表 (src/analysis/script/runs.rs) を、測った出力 (guest/dwsct*.golden) から作る。
//!
//! 出力は、全ての字を単独で (改行で挟んで) 分析した値と、a の後に置いて分析した値の、同じ値の続く範囲。a の後でだけ a の値 (ラテン文字) になる
//! 字は共通の字、a の後で字の形の無い (shapes 1) 字は字の形の無い字、単独でだけ字の形の無い字は前の字に付く字 (異体字の選択)。

use sake_tablegen::table;

/// 字の数。
const POINTS: usize = 0x11_0000;
/// ゲストが全ての字を回す面。他の面はどの字も用字系 0 (docs/measured/dwrite.md)。
const SWEPT: [usize; 5] = [0, 1, 2, 3, 14];
/// 字の形の無い字の値 (用字系の番号と、字の形の印)。
const BLANK: (u16, u32) = (1, 1);
/// 共通の字の単独の値。
const NONE: (u16, u32) = (0, 0);
/// ラテン文字の値。
const LATIN: (u16, u32) = (49, 0);

/// 範囲の組 `XXXXXX-XXXXXX=用字系/印` を `into` に写す。
fn spread(item: &str, into: &mut [Option<(u16, u32)>]) -> Option<()> {
    let (range, value) = item.split_once('=')?;
    let (first, last) = range.split_once('-')?;
    let (script, shapes) = value.split_once('/')?;
    let value = (script.parse().ok()?, shapes.parse().ok()?);
    let (first, last) = (usize::from_str_radix(first, 16).ok()?, usize::from_str_radix(last, 16).ok()?);
    into.get_mut(first..=last)?.fill(Some(value));
    Some(())
}

/// 字の分類。
enum Kind {
    /// 用字系の決まらない字 (表に載せない)。
    Unknown,
    /// 表の列挙子。
    Named(String),
}

/// 単独の値と a の後の値の分類。分類できなければ `None`。
fn kind(alone: (u16, u32), after: (u16, u32)) -> Option<Kind> {
    let named = |name: &str| Some(Kind::Named(name.to_owned()));
    match (alone, after) {
        (_, BLANK) => named("Kind::Blank"),
        (BLANK, _) => named("Kind::Joiner"),
        (NONE, LATIN) => named("Kind::Common"),
        (NONE, NONE) => Some(Kind::Unknown),
        ((script, 0), after) if after == alone => named(&format!("Kind::Script({script})")),
        _ => None,
    }
}

/// 測った出力 `golden` の、用字系 0 でない範囲の表の Rust のソース。
///
/// # Errors
/// 読めない行か、全ての字の値が無いか、分類できない値の組。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut alone = vec![None; POINTS];
    let mut after = vec![None; POINTS];
    let mut into = None;
    for line in golden.lines() {
        match line.trim() {
            "table alone" => into = Some(&mut alone),
            "table after-a" => into = Some(&mut after),
            other if other.starts_with("analyzer-release") => into = None,
            other => {
                if let Some(into) = into.as_deref_mut() {
                    for item in other.split_whitespace() {
                        spread(item, into).ok_or_else(|| format!("読めない範囲: {item}"))?;
                    }
                }
            }
        }
    }
    let mut ranges: Vec<(usize, usize, String)> = Vec::new();
    for (point, (alone, after)) in alone.iter().zip(&after).enumerate() {
        let (alone, after) = match (alone, after) {
            (Some(alone), Some(after)) => (alone, after),
            // ゲストが回さない面の字は用字系 0。
            (None, None) if !SWEPT.contains(&(point >> 16)) => continue,
            _ => return Err(format!("値の無い字: {point:x}")),
        };
        let Kind::Named(kind) = kind(*alone, *after).ok_or_else(|| format!("分類できない字: {point:x}"))? else { continue };
        match ranges.last_mut() {
            Some((_, end, known)) if *known == kind && end.checked_add(1) == Some(point) => *end = point,
            Some(_) | None => ranges.push((point, point, kind)),
        }
    }
    if ranges.is_empty() {
        return Err("範囲が無い".to_owned());
    }
    let rows: Vec<String> = ranges.iter().map(|(first, last, kind)| format!("({first:#x}, {last:#x}, {kind})")).collect();
    Ok(table("用字系の分類の、文字の順の範囲 (初め、終わり、分類)。無い文字は用字系 0。", "static KINDS", "(u32, u32, Kind)", &rows))
}
