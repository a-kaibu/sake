//! Windows 実機で測った文字の種類の表とフォントごとの値 (guest/dxfont.golden と日本語版の guest/dxfont.ja-golden、書き方は
//! guest/dxfont.c) から、sake の表 (`OUT_DIR/scripts_table.rs` と `OUT_DIR/measured_fonts_table.rs`) を作る。
//! フォントの表の形は crates/sake/src/win/gdi32/text/measured.rs の `MeasuredFont` と同じ。
//!
//! 行の書き方 (語は全て 16 進):
//! - `scripts.count=N` と、その後の N 個の ` W0,W1` (SCRIPT_PROPERTIES の二語)。
//! - 節の名前 (`arial14` など) の後の ` language=V` (GetFontLanguageInfo)、` metrics.w=TRUE error=E W0,..,W14` (TEXTMETRICW の
//!   60 バイト)、` metrics.a=TRUE error=E W0,..,W13` (TEXTMETRICA の 53 バイト、残りの三バイトは書かれなかった 0xCC)、
//!   ` properties=0x0 error=0x0 0x10,W1,W2,W3` (SCRIPT_FONTPROPERTIES)。

use crate::emit::{Lines, table};
use crate::indexed::hex;

/// guest/dxfont.c が測った節の名前と、論理フォントの頭の七語 (高さ・幅・傾き・向き・太さ・文字集合など・品質など) と名前。
const SECTIONS: [(&str, [u32; 7], &str); 3] = [
    ("arial14", [14, 0, 0, 0, 400, 0x0100_0000, 0x0004_0000], "Arial"),
    ("arial15b", [15, 0, 0, 0, 700, 0x0100_0000, 0x0004_0000], "Arial"),
    ("gothic", [16, 0, 0, 0, 400, 0x0100_0000, 0x0004_0000], "MS Gothic"),
];

/// 名前 `name` の行の、答えとエラーの後の `N` 語。答えが `answer` でなければ失敗する。
fn words<const N: usize>(section: &[&str], name: &str, answer: u32) -> Result<[u32; N], String> {
    let prefix = format!(" {name}=");
    let line = section.iter().find_map(|line| line.strip_prefix(prefix.as_str())).ok_or_else(|| format!("{name} の行が無い"))?;
    let mut parts = line.split(' ');
    if hex(parts.next().unwrap_or(""))? != answer {
        return Err(format!("{name} の答えが {answer} でない: {line}"));
    }
    let listed = parts.nth(1).ok_or_else(|| format!("{name} の語が無い: {line}"))?;
    let found = listed.split(',').map(hex).collect::<Result<Vec<_>, _>>()?;
    <[u32; N]>::try_from(found.as_slice()).map_err(|_| format!("{name} が {N} 語でない: {line}"))
}

/// 一つの節から `MeasuredFont` の字句。
fn font(golden: &str, (name, header, face): (&str, [u32; 7], &str)) -> Result<String, String> {
    let mut section = Vec::new();
    let mut lines = golden.lines().skip_while(|line| *line != name);
    lines.next().ok_or_else(|| format!("{name} の節が無い"))?;
    for line in lines {
        if !line.starts_with(' ') {
            break;
        }
        section.push(line);
    }
    let language = section.iter().find_map(|line| line.strip_prefix(" language=")).ok_or_else(|| format!("{name} の language の行が無い"))?;
    let wide: [u32; 15] = words(&section, "metrics.w", 1)?;
    let narrow: [u32; 14] = words(&section, "metrics.a", 1)?;
    if narrow.first_chunk::<11>() != wide.first_chunk::<11>() {
        return Err(format!("{name} の TEXTMETRICA と TEXTMETRICW の寸法が違う"));
    }
    let [size, a, b, c]: [u32; 4] = words(&section, "properties", 0)?;
    if size != 16 {
        return Err(format!("{name} の SCRIPT_FONTPROPERTIES の大きさが 16 でない"));
    }
    let bytes: Vec<u8> = narrow.iter().skip(11).flat_map(|word| word.to_le_bytes()).collect();
    let Some((tail, past)) = bytes.split_first_chunk::<9>() else { return Err(format!("{name} の TEXTMETRICA が短い")) };
    if past != [0xCC, 0xCC, 0xCC] {
        return Err(format!("{name} の TEXTMETRICA の終わりの三バイトを書いている"));
    }
    Ok(format!("MeasuredFont {{ header: {header:?}, face: b{face:?}, language: {:#x}, wide: {wide:?}, tail: {tail:?}, properties: {:?} }}", hex(language)?, [a, b, c]))
}

/// guest/dxfont.golden から文字の種類の表 `SCRIPTS`。
///
/// # 契約
/// - 拒む: 数の行が無いか、行の数が違えば `Err`
/// - 後: SCRIPT_PROPERTIES の二語の並びの Rust のソース
pub fn scripts(golden: &str) -> Result<String, String> {
    let mut lines = golden.lines().skip_while(|line| !line.starts_with("scripts.count="));
    let count = hex(lines.next().and_then(|line| line.strip_prefix("scripts.count=")).ok_or("scripts.count の行が無い")?)?;
    let mut items = Vec::new();
    for _ in 0..count {
        let line = lines.next().unwrap_or("");
        let (first, second) = line.strip_prefix(' ').and_then(|rest| rest.split_once(',')).ok_or_else(|| format!("二語でない行: {line}"))?;
        items.push(format!("[{:#x}, {:#x}]", hex(first)?, hex(second)?));
    }
    let mut out = format!("/// 文字の種類の数。\npub(super) const SCRIPT_COUNT: u32 = {count};\n");
    out.push_str(&table("文字の種類ごとの SCRIPT_PROPERTIES の二語。", "pub(super) static SCRIPTS", "[u32; 2]", &items));
    Ok(out)
}

/// guest/dxfont.golden (1252) と guest/dxfont.ja-golden (932) からフォントの表 `WESTERN_FONTS` と `JAPANESE_FONTS`。
///
/// # 契約
/// - 拒む: 節か行が欠けるか、書き方が違えば `Err`
/// - 後: 測ったフォントごとの値の並びの Rust のソース
pub fn fonts(western: &str, japanese: &str) -> Result<String, String> {
    let mut out = String::new();
    for (doc, name, golden) in [("英語版 Windows (1252) で測ったフォント。", "WESTERN_FONTS", western), ("日本語版 Windows (932) で測ったフォント。", "JAPANESE_FONTS", japanese)] {
        let items = SECTIONS.iter().map(|section| font(golden, *section)).collect::<Result<Vec<_>, _>>()?;
        out.line(format_args!("{}", table(doc, &format!("static {name}"), "MeasuredFont", &items)));
    }
    Ok(out)
}
