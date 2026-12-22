//! 1252 の最も近い文字への置き換えの表 (`OUT_DIR/bestfit_table.rs`) を、Windows 実機の出力 guest/bestfit.golden から作る。
//!
//! 行 (書き方は guest/bestfit.c) は `fit.HH=LL:BB ...`: U+HHLL が 1252 のバイト BB になる (書かれない U+0080 からの単位は `?`)。
//! 行と単位が順でないか、読めない組があれば、ビルドを失敗させる。

use crate::emit::table;

/// 16 進の数。
fn hex(text: &str) -> Result<u16, String> {
    u16::from_str_radix(text, 16).map_err(|error| format!("{text}: {error}"))
}

/// 表の Rust。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut found: Vec<(u16, u8)> = Vec::new();
    for line in golden.lines() {
        let Some((page, pairs)) = line.strip_prefix("fit.").and_then(|rest| rest.split_once('=')) else { continue };
        let page = hex(page)? << 8;
        for pair in pairs.split_whitespace() {
            let (low, byte) = pair.split_once(':').ok_or_else(|| format!(": の無い組: {pair}"))?;
            let unit = page | hex(low)?;
            let byte = u8::try_from(hex(byte)?).map_err(|error| format!("{pair}: {error}"))?;
            if found.last().is_some_and(|&(last, _)| last >= unit) {
                return Err(format!("単位の順でない: U+{unit:04X}"));
            }
            found.push((unit, byte));
        }
    }
    if found.is_empty() {
        return Err("fit. の行が無い".to_owned());
    }
    let items: Vec<String> = found.iter().map(|(unit, byte)| format!("({unit:#06x}, {byte:#04x})")).collect();
    Ok(table("U+0080 からの UTF-16 の単位の、最も近い 1252 のバイト (単位の順)。無い単位は `?`。", "static WESTERN_FIT", "(u16, u8)", &items))
}
