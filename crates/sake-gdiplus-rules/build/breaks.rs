//! GDI+ の文章の折り返しの、字の種類の表を、Windows 実機の出力 (guest/gdipbrk.golden) から作る。
//!
//! 出力の行 (書き方は guest/gdipbrk.c):
//! - `kind` 字 続くとき 空白を挟むとき 八つの組 幅: 種類の代わりの字と、全ての種類の代わりの字との間で折り返せるか (`/` か `.`)。
//! - `same` 初め 終わり と、両端の (八つの組, 幅): 同じ種類の字の範囲。
//! - `lone` 初め 終わり と、両端の幅: 種類の分からない、短い文章の測り方でだけ測れる字の範囲。
//!
//! 範囲の両端の答えが違うか、どの種類の答えとも違うか、範囲が順に並んでいなければ、ビルドを失敗させる。

use std::collections::BTreeMap;

use sake_tablegen::Lines;

/// 種類の名前 (guest/gdipbrk.c の KINDS の順)。
const NAMES: [&str; 17] = ["Letter", "Digit", "Ideograph", "Small", "Closing", "Opening", "Exclamation", "Percent", "Hyphen", "Quote", "Currency", "Space", "Leader", "Comma", "Slash", "Glue", "Dash"];
/// 短い文章の測り方で測った、一字と `A` の幅。
const SIMPLE: &str = "41ae8aaa";
/// 短い文章の測り方で測った、行の終わりで引かれる U+0020 と `A` の幅。
const BLANK: &str = "41593556";
/// 行に割り付ける測り方で測った、一字と `A` の幅。
const LAID: &str = "41ae8000";
/// 行に割り付ける測り方で測った、行の終わりで数えない U+3000 と `A` の幅。
const LAID_BLANK: &str = "41592000";

/// 種類の代わりの字の行。
struct Kind {
    adjacent: u32,
    spaced: u32,
    signature: String,
}

/// 字の範囲。
struct Range {
    first: u16,
    last: u16,
    kind: Option<usize>,
    simple: bool,
}

fn unit(text: &str) -> Result<u16, String> {
    text.parse().map_err(|_| format!("字の番号でない: {text}"))
}

/// `/` の所だけが 1 のビット列。初めの字が最も下のビット。
fn bits(marks: &str) -> Result<u32, String> {
    if marks.len() != NAMES.len() {
        return Err(format!("種類の数と違う長さ: {marks}"));
    }
    marks.chars().rev().try_fold(0_u32, |bits, mark| match mark {
        '/' => Ok(bits << 1 | 1),
        '.' => Ok(bits << 1),
        _ => Err(format!("知らない印: {marks}")),
    })
}

/// 範囲の行の欄 `rest` の、初めと終わりの字と、残りの欄。
fn bounds<'a, 'b>(rest: &'a [&'b str], line: &str) -> Result<((u16, u16), &'a [&'b str]), String> {
    match rest.split_first_chunk::<2>() {
        Some(([first, last], ends)) => Ok(((unit(first)?, unit(last)?), ends)),
        None => Err(format!("範囲の無い行: {line}")),
    }
}

/// 範囲の両端の答え `ends` が同じなら、その答え。
fn same<'a, const N: usize>(ends: &[&'a str], line: &str) -> Result<[&'a str; N], String> {
    match ends.split_at_checked(N) {
        Some((first, last)) if first == last => first.try_into().map_err(|_| format!("欄の数が違う: {line}")),
        Some(_) | None => Err(format!("範囲の両端の答えが違う: {line}")),
    }
}

/// 幅 `width` は、短い文章の測り方の幅か。
fn simple(width: &str) -> Result<bool, String> {
    match width {
        SIMPLE | BLANK => Ok(true),
        LAID | LAID_BLANK => Ok(false),
        _ => Err(format!("知らない幅: {width}")),
    }
}

/// 出力 `golden` から、種類と範囲の表の Rust を作る。
///
/// # Errors
/// 行の形が違うか、確かめる事実に合わなければ、その説明。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut kinds: Vec<Kind> = Vec::new();
    let mut ranges = Vec::new();
    for line in golden.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        let Some((kind, rest)) = fields.split_first() else { return Err("空の行がある".to_owned()) };
        match *kind {
            "kind" => {
                let [_, adjacent, spaced, signature, _] = *rest else { return Err(format!("種類の行の欄の数が違う: {line}")) };
                if kinds.iter().any(|kind| kind.signature == signature) {
                    return Err(format!("八つの組で見分けられない種類: {line}"));
                }
                kinds.push(Kind { adjacent: bits(adjacent)?, spaced: bits(spaced)?, signature: signature.to_owned() });
            }
            "same" => {
                let ((first, last), ends) = bounds(rest, line)?;
                let [signature, width] = same(ends, line)?;
                let kind = kinds.iter().position(|kind| kind.signature == signature).ok_or_else(|| format!("どの種類とも違う字: {line}"))?;
                ranges.push(Range { first, last, kind: Some(kind), simple: simple(width)? });
            }
            "lone" => {
                let ((first, last), ends) = bounds(rest, line)?;
                let [width] = same(ends, line)?;
                ranges.push(Range { first, last, kind: None, simple: simple(width)? });
            }
            _ => return Err(format!("知らない行: {line}")),
        }
    }
    if kinds.len() != NAMES.len() {
        return Err("種類の数が違う".to_owned());
    }
    ranges.sort_by_key(|range| range.first);
    let apart = ranges.iter().zip(ranges.iter().skip(1)).all(|(range, next)| range.last < next.first);
    if !apart || ranges.iter().any(|range| range.last < range.first) {
        return Err("重なる範囲がある".to_owned());
    }
    let mut out = String::new();
    out.line(format_args!("impl Kind {{"));
    for (doc, name, bits) in [
        ("この種類のビット", "bit", (0..NAMES.len()).map(|at| 1 << at).collect::<Vec<u32>>()),
        ("この種類の字との間で折り返せる、続く字の種類のビット列", "adjacent", kinds.iter().map(|kind| kind.adjacent).collect()),
        ("この種類の字との間で折り返せる、空白を挟む字の種類のビット列", "spaced", kinds.iter().map(|kind| kind.spaced).collect()),
    ] {
        out.line(format_args!("    /// {doc}。"));
        out.line(format_args!("    const fn {name}(self) -> u32 {{"));
        out.line(format_args!("        match self {{"));
        let mut arms: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        for (kind, bits) in NAMES.iter().zip(bits) {
            arms.entry(bits).or_default().push(format!("Kind::{kind}"));
        }
        for (bits, kinds) in arms {
            out.line(format_args!("            {} => {bits:#07x},", kinds.join(" | ")));
        }
        out.line(format_args!("        }}"));
        out.line(format_args!("    }}"));
    }
    out.line(format_args!("}}"));
    out.line(format_args!("/// 測った字の範囲 (字の順)。"));
    out.line(format_args!("static RANGES: [Range; {}] = [", ranges.len()));
    for Range { first, last, kind, simple } in &ranges {
        let kind = match kind.and_then(|kind| NAMES.get(kind)) {
            Some(name) => format!("Some(Kind::{name})"),
            None => "None".to_owned(),
        };
        out.line(format_args!("    Range {{ first: {first:#06x}, last: {last:#06x}, kind: {kind}, simple: {simple} }},"));
    }
    out.line(format_args!("];"));
    Ok(out)
}
