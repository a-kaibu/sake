//! Windows 実機で測った文字の種類 (guest/ctype.golden) と大文字・小文字の写し (guest/casemap.golden) から、sake の表
//! (`OUT_DIR/ctype_table.rs`) を作る。表の形は crates/sake/src/win/kernel32/ctype.rs と同じ。
//!
//! 表は実機の出力だけから作り、推測で埋めない。出力が表の形に収まらなければ (256 単位の問いが TRUE でない、
//! 入れ物の後ろに書いた、一単位ずつ問うと値が違う、写しの長さが変わる、ロケールで写しが違う)、ビルドを失敗させる。
//!
//! guest/ctype.golden の行 (書き方は guest/ctype.c):
//! - c1.AAAA-BBBB=V・c2.・c3.: CT_CTYPE1・CT_CTYPE2・CT_CTYPE3 の値が V の単位の続き。0000 から FFFF まで隙間も重なりも無い。
//! - gst.*: 関数の約束 (表には使わない。sake の実装と試験が比べる)。
//!
//! guest/casemap.golden の行 (書き方は guest/casemap.c):
//! - lower.AAAA=BBBB・upper.AAAA=BBBB: LCMapStringW の LCMAP_LOWERCASE・LCMAP_UPPERCASE で変わる単位 (単位の順)。
//! - lcm.*: 関数の約束 (表には使わない)。

use std::fmt::Write as _;

/// 16 進の 16 ビット (前置き無し)。
fn unit(text: &str) -> Result<u16, String> {
    u16::from_str_radix(text, 16).map_err(|error| format!("{text}: {error}"))
}

/// 種類の値の続きを読む。0000 から FFFF まで隙間も重なりも無ければ (始め, 終わり, 値) の列。
fn runs(golden: &str, prefix: &str) -> Result<Vec<(u16, u16, u16)>, String> {
    let mut found = Vec::new();
    let mut next = 0u32;
    for line in golden.lines() {
        let Some(rest) = line.strip_prefix(prefix) else { continue };
        let (span, value) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
        let (start, end) = span.split_once('-').ok_or_else(|| format!("- の無い行: {line}"))?;
        let (start, end, value) = (unit(start)?, unit(end)?, unit(value)?);
        if u32::from(start) != next || end < start {
            return Err(format!("続きに隙間か重なりがある: {line}"));
        }
        next = u32::from(end).saturating_add(1);
        found.push((start, end, value));
    }
    if next != 0x1_0000 {
        return Err(format!("{prefix} の続きが FFFF で終わらない"));
    }
    Ok(found)
}

/// 写しで変わる単位を読む (単位の順)。
fn changes(golden: &str, prefix: &str) -> Result<Vec<(u16, u16)>, String> {
    let mut found: Vec<(u16, u16)> = Vec::new();
    for line in golden.lines() {
        let Some(rest) = line.strip_prefix(prefix) else { continue };
        let (from, to) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
        let (from, to) = (unit(from)?, unit(to)?);
        if found.last().is_some_and(|&(last, _)| last >= from) || from == to {
            return Err(format!("単位の順でないか変わらない写し: {line}"));
        }
        found.push((from, to));
    }
    Ok(found)
}

/// `golden` の全ての行が `known` のどれかで始まるか。
fn only(golden: &str, known: &[&str]) -> Result<(), String> {
    match golden.lines().find(|line| !known.iter().any(|prefix| line.starts_with(prefix))) {
        Some(line) => Err(format!("表の形に収まらない行: {line}")),
        None => Ok(()),
    }
}

/// guest/ctype.golden から `CTYPE1`・`CTYPE2`・`CTYPE3` (値の続き) を、guest/casemap.golden から `LOWER`・`UPPER` (変わる単位) を作る。
pub fn generate(golden: &str, casemap: &str) -> Result<String, String> {
    only(golden, &["c1.", "c2.", "c3.", "gst.", "ctype: start", "ctype: exit"])?;
    only(casemap, &["lower.", "upper.", "lcm.", "casemap: start", "casemap: exit"])?;
    let mut out = String::new();
    for (name, prefix) in [("CTYPE1", "c1."), ("CTYPE2", "c2."), ("CTYPE3", "c3.")] {
        let found = runs(golden, prefix)?;
        writeln!(out, "/// guest/ctype.golden の {prefix} (始め, 終わり, 値)。").map_err(|error| error.to_string())?;
        write!(out, "pub(super) static {name}: [(u16, u16, u16); {}] = [", found.len()).map_err(|error| error.to_string())?;
        for (start, end, value) in found {
            write!(out, "({start:#06x}, {end:#06x}, {value:#06x}),").map_err(|error| error.to_string())?;
        }
        out.push_str("];\n");
    }
    for (name, prefix) in [("LOWER", "lower."), ("UPPER", "upper.")] {
        let found = changes(casemap, prefix)?;
        writeln!(out, "/// guest/casemap.golden の {prefix} (元, 写し)。").map_err(|error| error.to_string())?;
        write!(out, "pub(super) static {name}: [(u16, u16); {}] = [", found.len()).map_err(|error| error.to_string())?;
        for (from, to) in found {
            write!(out, "({from:#06x}, {to:#06x}),").map_err(|error| error.to_string())?;
        }
        out.push_str("];\n");
    }
    Ok(out)
}
