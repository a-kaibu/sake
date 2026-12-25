//! EnumSystemLocalesEx の地域と GetLocaleInfoEx の値 (guest/localesex.golden) から、sake の表
//! (`OUT_DIR/locale_names_table.rs`) を作る。
//!
//! guest/localesex.golden の行 (書き方は guest/localesex.c):
//! - `loc.<名前> flags=<旗> lparam=00005678|<値>|...`: 列挙の順の地域と、9 つの種類の GetLocaleInfoEx の値。
//!   ASCII でない文字と `\`・`|` は `\uXXXX`。
//!
//! guest/localedef.golden の行 (書き方は guest/localedef.c) から既定の地域の全ての種類の表 (`OUT_DIR/locale_defaults_table.rs`):
//! - `def.<名前>.<種類>=|値` か `=!000003ec`: 文字列の値か ERROR_INVALID_FLAGS。
//! - `num.<名前>.<種類>=<16 進>` か `=!000003ec`: LOCALE_RETURN_NUMBER の数か ERROR_INVALID_FLAGS。
//!
//! guest/localealt.golden の行 (書き方は guest/localealt.c) から並べ方だけが違う地域の表 (`OUT_DIR/locale_alternates_table.rs`):
//! - `0x00000004 <名前> flags=0x00000004`: LOCALE_ALTERNATE_SORTS の列挙の順の地域。
//!
//! 表は実機の出力だけから作る。旗が 0x11・0x21 でないか、値が 9 つでないか、値が誤り (`!`) なら、ビルドを失敗させる。

use sake_tablegen::Lines;

/// `\uXXXX` を戻した文字列。
pub fn unescape(text: &str) -> Result<String, String> {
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
        rows.line(format_args!("    Named {{ name: {:?}, kind: {kind}, values: [{}] }},", unescape(name)?, quoted.join(", ")));
        count = count.saturating_add(1);
    }
    let mut out = String::new();
    out.item("guest/localesex.golden の列挙の順の地域。", format_args!("pub(super) static NAMED: [Named; {count}] = [\n{rows}];"));
    Ok(out)
}

/// guest/localealt.golden から `ALTERNATES` (列挙の順の、並べ方だけが違う地域の名前と旗) を作る。
pub fn alternates(golden: &str) -> Result<String, String> {
    let mut rows = String::new();
    let mut count = 0usize;
    for line in golden.lines() {
        let Some((name, flags)) = line.strip_prefix("0x00000004 ").and_then(|rest| rest.split_once(" flags=0x")) else { continue };
        let flags = u32::from_str_radix(flags, 16).map_err(|error| format!("{line}: {error}"))?;
        rows.line(format_args!("    ({name:?}, {flags:#x}),"));
        count = count.saturating_add(1);
    }
    if count == 0 {
        return Err("並べ方だけが違う地域が無い".to_owned());
    }
    let mut out = String::new();
    out.item("guest/localealt.golden の列挙の順の、並べ方だけが違う地域の名前と、呼び戻しへ渡す旗。", format_args!("pub(super) static ALTERNATES: [(&str, u32); {count}] = [\n{rows}];"));
    Ok(out)
}

/// guest/localedef.golden の値の欄。`!000003ec` (ERROR_INVALID_FLAGS) は `None`、他の誤りは失敗。
fn defined<'a>(value: &'a str, line: &str) -> Result<Option<&'a str>, String> {
    match value.strip_prefix('!') {
        Some("000003ec") => Ok(None),
        Some(other) => Err(format!("知らない誤り {other}: {line}")),
        None => Ok(Some(value)),
    }
}

/// guest/localedef.golden から `DEFAULTS` (既定の地域の名前・種類・文字列・数) を作る。`def.` と `num.` の行は同じ名前と
/// 種類の対で並ぶ。
pub fn defaults(golden: &str) -> Result<String, String> {
    let mut rows = String::new();
    let mut count = 0usize;
    let mut pending: Option<(String, String, String)> = None;
    for line in golden.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(rest) = line.strip_prefix("def.") {
            let (key, value) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
            let (name, lctype) = key.split_once('.').ok_or_else(|| format!("種類の無い行: {line}"))?;
            let text = match defined(value, line)? {
                None => "None".to_owned(),
                Some(text) => format!("Some({:?})", unescape(text.strip_prefix('|').ok_or_else(|| format!("| の無い値: {line}"))?)?),
            };
            if pending.replace((name.to_owned(), lctype.to_owned(), text)).is_some() {
                return Err(format!("num. の無い def.: {line}"));
            }
        } else if let Some(rest) = line.strip_prefix("num.") {
            let (key, value) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
            let (name, lctype, text) = pending.take().ok_or_else(|| format!("def. の無い num.: {line}"))?;
            if key != format!("{name}.{lctype}") {
                return Err(format!("def. と対にならない num.: {line}"));
            }
            let number = match defined(value, line)? {
                None => "None".to_owned(),
                Some(hex) => format!("Some({:#x})", u32::from_str_radix(hex, 16).map_err(|error| format!("{line}: {error}"))?),
            };
            let lctype = u32::from_str_radix(&lctype, 16).map_err(|error| format!("{line}: {error}"))?;
            rows.line(format_args!("    Defaulted {{ name: {name:?}, lctype: {lctype:#x}, text: {text}, number: {number} }},"));
            count = count.saturating_add(1);
        }
    }
    if pending.is_some() || count == 0 {
        return Err("def. と num. の対が揃わない".to_owned());
    }
    let mut out = String::new();
    out.item("guest/localedef.golden の既定の地域の全ての種類。", format_args!("pub(super) static DEFAULTS: [Defaulted; {count}] = [\n{rows}];"));
    Ok(out)
}
