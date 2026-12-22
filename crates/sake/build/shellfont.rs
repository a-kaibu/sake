//! 日本語版 Windows 実機で測った MS Shell Dlg 2 の寸法 (guest/shelldlg.ja-golden、書き方は guest/shelldlg.c) と、日本語の字を引く
//! MS UI Gothic の大きさ (guest/shelllink.golden、書き方は guest/shelllink.c) から、sake の表 (`OUT_DIR/shell_font_table.rs`) を作る。
//! 表の形は crates/sake/src/win/gdi32/text/system/shell.rs の `ShellFont` と同じ。
//!
//! 使う行 (欄は `名前=値`、値は 16 進):
//! - `row`: lfHeight の値 asked と太さ weight (400 と 700) の TEXTMETRICA の値と、0x20 から 0x7E の一字ずつの幅 ascii (一字 2 桁)。
//! - 大きさの `row`: 太さ 400 の lfHeight の値 asked と、同じ画素になる MS UI Gothic の em の画素の数 size。太さ 700 も同じ大きさ。

use crate::emit::{Lines, table};
use crate::indexed::hex;

/// 行 `line` の欄 `name` の字句。
fn field<'a>(line: &'a str, name: &str) -> Result<&'a str, String> {
    let prefix = format!("{name}=");
    line.split(' ').find_map(|part| part.strip_prefix(prefix.as_str())).ok_or_else(|| format!("{name} の欄が無い: {line}"))
}

/// 行 `line` の欄 `name` の値。
fn value(line: &str, name: &str) -> Result<u32, String> {
    hex(field(line, name)?)
}

/// 一字 2 桁の 16 進の並び `digits` の 95 字の幅。
fn widths(digits: &str) -> Result<Vec<u8>, String> {
    let digit = |byte: u8| char::from(byte).to_digit(16).and_then(|digit| u8::try_from(digit).ok());
    let mut found = Vec::new();
    for pair in digits.as_bytes().chunks(2) {
        let [high, low] = pair else { return Err(format!("ascii の桁が奇数: {digits}")) };
        let (Some(high), Some(low)) = (digit(*high), digit(*low)) else { return Err(format!("ascii が 16 進でない: {digits}")) };
        found.push(high << 4 | low);
    }
    if found.len() == 95 { Ok(found) } else { Err(format!("ascii が 95 字でない: {digits}")) }
}

/// 行 `line` の `ShellFont` の字句。`linked` はつないだ MS UI Gothic の em の画素の数。
fn font(line: &str, linked: u32) -> Result<String, String> {
    let (asked, height, ascent) = (value(line, "asked")?.cast_signed(), value(line, "height")?, value(line, "ascent")?);
    if value(line, "external")? != 0 {
        return Err(format!("外側の余白がある: {line}"));
    }
    let descent = height.checked_sub(ascent).ok_or_else(|| format!("基線が行の外: {line}"))?;
    let (internal, average, maximum) = (value(line, "internal")?, value(line, "ave")?, value(line, "max")?);
    let ascii = widths(field(line, "ascii")?)?;
    Ok(format!("ShellFont {{ asked: {asked}, ascent: {ascent}, descent: {descent}, internal: {internal}, average: {average}, maximum: {maximum}, linked: {linked}, ascii: {ascii:?} }}"))
}

/// guest/shelldlg.ja-golden と guest/shelllink.golden から、太さ 400 と 700 の表 `SHELL_FONTS` と、全ての高さで同じ値。
///
/// # 契約
/// - 拒む: 欄が欠けるか、書き方が違うか、太さの順が 400・700 の繰り返しでないか、文字の範囲・ピッチ・文字集合が行で違うか、大きさの行の高さの並びが違えば `Err`
/// - 後: 測った値の並びの Rust のソース
pub fn fonts(golden: &str, links: &str) -> Result<String, String> {
    let rows: Vec<&str> = golden.lines().filter(|line| line.starts_with("row ")).collect();
    let links: Vec<&str> = links.lines().filter(|line| line.starts_with("row ")).collect();
    if links.len().checked_mul(2) != Some(rows.len()) {
        return Err(format!("寸法の行 {} と大きさの行 {} が揃わない", rows.len(), links.len()));
    }
    let first = rows.first().ok_or("row の行が無い")?;
    let (chars, pitch) = (value(first, "chars")?, value(first, "pitch")?);
    let mut items = Vec::new();
    for (pair, link) in rows.chunks(2).zip(links) {
        let [plain, bold] = pair else { return Err("太さ 700 の行が無い".into()) };
        let (asked, linked) = (value(link, "asked")?, value(link, "size")?);
        if [value(plain, "asked")?, value(bold, "asked")?] != [asked, asked] || [value(plain, "weight")?, value(bold, "weight")?] != [400, 700] {
            return Err(format!("太さの順が違う: {plain}"));
        }
        for line in pair {
            if [value(line, "chars")?, value(line, "pitch")?, value(line, "charset")?] != [chars, pitch, 0x80] {
                return Err(format!("文字の範囲かピッチか文字集合が違う: {line}"));
            }
        }
        items.push(format!("[{}, {}]", font(plain, linked)?, font(bold, linked)?));
    }
    let mut out = String::new();
    out.item("tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar。", format_args!("const SHELL_CHARS: [u8; 4] = {:?};", chars.to_be_bytes()));
    out.item("tmPitchAndFamily。", format_args!("const SHELL_PITCH: u8 = {pitch};"));
    out.put(format_args!("{}", table("高さごとの、太さ 400 と 700 の寸法。", "pub(super) static SHELL_FONTS", "[ShellFont; 2]", &items)));
    Ok(out)
}
