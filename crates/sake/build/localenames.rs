//! EnumSystemLocalesEx の地域と GetLocaleInfoEx の値 (guest/localesex.golden) から、sake の表
//! (`OUT_DIR/locale_names_table.rs`) を作る。
//!
//! guest/localesex.golden の行 (書き方は guest/localesex.c):
//! - `loc.<名前> flags=<旗> lparam=00005678|<値>|...`: 列挙の順の地域と、9 つの種類の GetLocaleInfoEx の値。
//!   ASCII でない文字と `\`・`|` は `\uXXXX`。
//!
//! 表は実機の出力だけから作る。旗が 0x11・0x21 でないか、値が 9 つでないか、値が誤り (`!`) なら、ビルドを失敗させる。

use std::fmt::Write as _;

/// `\uXXXX` を戻した文字列。
fn unescape(text: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("\\u") {
        out.push_str(rest.get(..at).ok_or("切れ目")?);
        let hex = rest.get(at.saturating_add(2)..at.saturating_add(6)).ok_or_else(|| format!("短い \\u: {text}"))?;
        let unit = u32::from_str_radix(hex, 16).map_err(|error| format!("{text}: {error}"))?;
        out.push(char::from_u32(unit).ok_or_else(|| format!("文字でない \\u{hex}"))?);
        rest = rest.get(at.saturating_add(6)..).ok_or("切れ目")?;
    }
    out.push_str(rest);
    Ok(out)
}

/// guest/localesex.golden から `NAMED` (列挙の順の地域の名前・種類・値) を作る。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut rows = String::new();
    let mut count = 0usize;
    for line in golden.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some(rest) = line.strip_prefix("loc.") else { continue };
        let mut fields = rest.split('|');
        let head = fields.next().ok_or_else(|| format!("空の行: {line}"))?;
        let (name, tail) = head.split_once(" flags=").ok_or_else(|| format!("flags= の無い行: {line}"))?;
        let kind = match tail.split_once(' ').map(|(flags, _)| flags) {
            Some("00000011") => "Kind::Neutral",
            Some("00000021") => "Kind::Specific",
            other => return Err(format!("知らない旗 {other:?}: {line}")),
        };
        let values: Vec<&str> = fields.collect();
        if values.len() != 9 || values.iter().any(|value| value.starts_with('!')) {
            return Err(format!("値が 9 つの文字列でない: {line}"));
        }
        let mut quoted = Vec::new();
        for value in values {
            quoted.push(format!("{:?}", unescape(value)?));
        }
        writeln!(rows, "    Named {{ name: {:?}, kind: {kind}, values: [{}] }},", unescape(name)?, quoted.join(", ")).map_err(|error| error.to_string())?;
        count = count.saturating_add(1);
    }
    let mut out = String::new();
    writeln!(out, "/// guest/localesex.golden の列挙の順の地域。").map_err(|error| error.to_string())?;
    writeln!(out, "pub(super) static NAMED: [Named; {count}] = [\n{rows}];").map_err(|error| error.to_string())?;
    Ok(out)
}
