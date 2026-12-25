//! 文字セットの組 (TranslateCharsetInfo) の表を Windows 実機の出力 guest/charset.golden から作る。

use sake_tablegen::Lines;
use crate::indexed::{MARK, value_error};
use sake_tablegen::hex;

/// `info: ` の語の並び。
fn words(text: &str) -> Result<Vec<u32>, String> {
    text.split_whitespace().map(hex).collect()
}

/// guest/charset.golden の `charset K ok=1 error=E info: ...` の行 (文字セット 0 から 255) から、文字セット・コードページ・
/// fsCsb の一つ目の語の組 `CHARSETS` を、`known: L OK P A B` の行から、ロケールとコードページ (組が無ければ 0) の表 `LOCALES` を作る。
///
/// 組の形 (fsUsb と二つ目の語が 0、文字セットが鍵と同じ、fsCsb が一つのビット) と、ロケールの組の fsCsb の二つ目の語
/// (0x10000 以上の一つ目の語はその値、他は 0x300030) が表に収まらなければ失敗。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut sets: Vec<(u32, u32, u32)> = Vec::new();
    let mut locales: Vec<(u32, u32)> = Vec::new();
    for line in golden.lines() {
        if let Some(rest) = line.strip_prefix("charset ") {
            let (key, rest) = rest.split_once(" ok=").ok_or_else(|| format!("ok の無い行: {line}"))?;
            let (ok, info) = rest.split_once(" info: ").ok_or_else(|| format!("info の無い行: {line}"))?;
            let (ok, error) = value_error(ok)?;
            let key = hex(key)?;
            if key > 0xFF || ok == 0 {
                continue;
            }
            match *words(info)? {
                [charset, page, 0, 0, 0, 0, bit, 0, _] if charset == key && bit.is_power_of_two() && error == MARK => sets.push((charset, page, bit)),
                _ => return Err(format!("表に収まらない文字セットの組: {line}")),
            }
        } else if let Some(rest) = line.strip_prefix("known: ") {
            let [locale, ok, page, bit, second] = <[u32; 5]>::try_from(words(rest)?).map_err(|_| format!("語が五つでない行: {line}"))?;
            if ok == 0 {
                locales.push((locale, 0));
                continue;
            }
            let wanted = if bit >= 0x1_0000 { bit } else { 0x0030_0030 };
            if second != wanted || !sets.iter().any(|(_, known, mask)| (*known, *mask) == (page, bit)) {
                return Err(format!("表に収まらないロケールの組: {line}"));
            }
            locales.push((locale, page));
        }
    }
    if sets.is_empty() || locales.is_empty() {
        return Err("文字セットの組かロケールの行が無い".to_owned());
    }
    locales.sort_unstable();
    let sets: Vec<String> = sets.iter().map(|(charset, page, bit)| format!("({charset:#x}, {page}, {bit:#x})")).collect();
    let locales: Vec<String> = locales.iter().map(|(locale, page)| format!("({locale:#x}, {page})")).collect();
    let mut out = String::new();
    out.item("Windows 実機で測った文字セット・コードページ・fsCsb の一つ目の語の組 (guest/charset.golden から build.rs が作る)。", format_args!("pub(super) const CHARSETS: [(u32, u32, u32); {}] = [{}];", sets.len(), sets.join(", ")));
    out.item("Windows 実機で測ったロケールとコードページ (Unicode だけのロケールは 0。番号の順。guest/charset.golden から build.rs が作る)。", format_args!("pub(super) static LOCALES: [(u32, u32); {}] = [{}];", locales.len(), locales.join(", ")));
    Ok(out)
}
