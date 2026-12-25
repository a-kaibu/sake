//! 地域の番号と名前の表 (`OUT_DIR/locale_ids_table.rs`) を guest/localetab.golden から、8.3 の名前の OEM の大文字の表
//! (`OUT_DIR/oem_upper_table.rs`) を guest/localeids.golden から、番号の表に無い書き方の表 (`OUT_DIR/locale_alias_table.rs`) を
//! guest/localeform.golden から作る。
//!
//! guest/localetab.golden の行 (書き方は guest/localetab.c):
//! - `<番号> [<名前>] <戻り> neutral [<名前>] <戻り> <国の無い名前を許す戻り>`: LCIDToLocaleName の答えと、それを
//!   LocaleNameToLCID に渡した答え。名前から同じ番号へ戻る行と、番号の小さい別の行の名前を持つ行がその番号の地域で、
//!   既定の地域を指す番号 (下の 10 ビットが 0) は表に入れない。
//!
//! guest/localeids.golden の行 (書き方は guest/localeids.c):
//! - `legal units=<始めの単位> oem=<16 バイト>`: 一つの単位の名前の CheckNameLegalDOS8Dot3W のバイト。使えなければ 0。
//!
//! guest/localeform.golden の行 (書き方は guest/localeform.c):
//! - `listed [<名前>] <番号> <国の無い名前を許す番号>` と `alias [<名前>] <番号> <国の無い名前を許す番号>`: LocaleNameToLCID の答え。
//!   番号の表に無い名前が、番号のある地域の別の書き方。
//!
//! 表は実機の出力だけから作る。同じ番号の行があるか、表に無い地域を指すなら、ビルドを失敗させる。

use sake_tablegen::{Lines, table};
use crate::oem::word;

/// guest/localetab.golden の一行の欄。
struct Row<'a> {
    /// 番号。
    id: u32,
    /// 国のある名前。
    specific: &'a str,
    /// 国の無い名前も許したときの名前。
    own: &'a str,
    /// その名前の、国のある地域の番号。
    back: u32,
    /// その名前の番号。
    same: u32,
}

/// 行 `line` の欄。
fn row(line: &str) -> Option<Row<'_>> {
    let (id, rest) = line.split_once(" [")?;
    let (specific, rest) = rest.split_once("] ")?;
    let (_, rest) = rest.split_once(" neutral [")?;
    let (own, rest) = rest.split_once("] ")?;
    let (back, same) = rest.split_once(' ')?;
    Some(Row { id: word(id).ok()?, specific, own, back: word(back).ok()?, same: word(same).ok()? })
}

/// guest/localetab.golden から `NUMBERED` (番号の順の地域) を作る。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut found: Vec<Row<'_>> = Vec::new();
    for line in golden.lines().map(str::trim_end).filter(|line| line.contains('[')) {
        let read = row(line).ok_or_else(|| format!("形の違う行: {line}"))?;
        if read.same != read.id && read.id.trailing_zeros() >= 10 {
            continue;
        }
        found.push(read);
    }
    found.sort_by_key(|row| row.id);
    for pair in found.windows(2) {
        if let [one, two] = pair && one.id == two.id {
            return Err(format!("同じ番号の行: {:#x}", one.id));
        }
    }
    for (index, read) in found.iter().enumerate() {
        if read.same != read.id && !found.iter().take(index).any(|known| known.id == read.same && known.own == read.own) {
            return Err(format!("名前の番号が小さい番号の行に無い: {:#x}", read.id));
        }
    }
    let rows: Vec<String> = found.iter().map(|row| format!("Numbered {{ id: {:#06x}, name: {:?}, specific_name: {:?}, specific_id: {:#06x} }}", row.id, row.own, row.specific, row.back)).collect();
    if rows.is_empty() {
        return Err("地域の行が無い".to_owned());
    }
    Ok(table("guest/localetab.golden の番号の順の地域。", "static NUMBERED", "Numbered", &rows))
}

/// guest/localeform.golden から `ALIASES` (`numbers` の表に無い、番号のある地域の名前) を作る。
pub fn aliases(golden: &str, numbers: &str) -> Result<String, String> {
    let known: Vec<&str> = numbers.lines().filter_map(row).map(|row| row.own).collect();
    let mut rows: Vec<String> = Vec::new();
    for line in golden.lines().map(str::trim_end) {
        let Some(rest) = line.strip_prefix("listed [").or_else(|| line.strip_prefix("alias [")) else { continue };
        let wrong = || format!("形の違う行: {line}");
        let (name, ids) = rest.split_once("] ").ok_or_else(wrong)?;
        let mut ids = ids.split(' ');
        let (id, neutral) = (word(ids.next().ok_or_else(wrong)?)?, word(ids.next().ok_or_else(wrong)?)?);
        let same = |known: &&str| known.replace('_', "-").eq_ignore_ascii_case(&name.replace('_', "-"));
        if !known.iter().any(same) {
            rows.push(format!("Alias {{ name: {name:?}, specific_id: {id:#06x}, id: {neutral:#06x} }}"));
        }
    }
    if rows.is_empty() {
        return Err("別の書き方の行が無い".to_owned());
    }
    Ok(table("guest/localeform.golden の、番号の表に無い書き方。", "static ALIASES", "Alias", &rows))
}

/// guest/localeids.golden から `OEM_UPPER` (UTF-16 の単位の順の、OEM の大文字のバイト) を作る。
pub fn oem_upper(golden: &str) -> Result<String, String> {
    let mut rows = String::new();
    let mut count = 0usize;
    for line in golden.lines().map(str::trim_end) {
        let Some((start, digits)) = line.strip_prefix("legal units=").and_then(|rest| rest.split_once(" oem=")) else { continue };
        let start = word(start)?;
        let bytes = digits.as_bytes().as_chunks::<2>();
        if bytes.0.len() != 16 || !bytes.1.is_empty() {
            return Err(format!("16 バイトでない行: {line}"));
        }
        for (unit, pair) in (start..).zip(bytes.0) {
            let text = std::str::from_utf8(pair).map_err(|error| format!("{line}: {error}"))?;
            let byte = u8::from_str_radix(text, 16).map_err(|error| format!("{line}: {error}"))?;
            if byte != 0 {
                rows.put(format_args!("({unit:#06x}, {byte:#04x}), "));
                count = count.saturating_add(1);
            }
        }
    }
    if count == 0 {
        return Err("legal units の行が無い".to_owned());
    }
    let mut out = String::new();
    out.item("guest/localeids.golden の legal units の行 (単位の順)。", format_args!("static OEM_UPPER: [(u16, u8); {count}] = [{rows}];"));
    Ok(out)
}
