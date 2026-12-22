//! 1252 の表に無い UTF-16 の単位を WideCharToMultiByte の既定の変換が似た文字のバイトにする表を、Windows 実機の出力
//! guest/bestfit.golden から作る。

use crate::indexed::hex;

/// guest/bestfit.golden の `<初めの単位>= <バイト> <バイト> …` の行から `WESTERN_BEST_FIT` (単位の昇順の、単位とバイト) を作る。
/// 単位が昇順でないか、一バイトにならなかった単位があれば失敗。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut entries: Vec<(u16, u8)> = Vec::new();
    for line in golden.lines() {
        let Some((first, bytes)) = line.split_once('=') else { continue };
        let mut unit = hex(first)?;
        for byte in bytes.split_whitespace() {
            let entry = (u16::try_from(unit).map_err(|error| format!("{line}: {error}"))?, u8::try_from(hex(byte)?).map_err(|error| format!("{line}: {error}"))?);
            if entries.last().is_some_and(|(before, _)| *before >= entry.0) {
                return Err(format!("単位が昇順でない: {line}"));
            }
            entries.push(entry);
            unit += 1;
        }
    }
    if entries.is_empty() {
        return Err("似た文字のバイトになる単位の行が無い".to_owned());
    }
    Ok(crate::emit::debug_table(
        "Windows 実機で測った、1252 の `WideCharToMultiByte` (旗 0) で `?` の他の一バイトになる 0x100 以上の単位とそのバイト (guest/bestfit.golden から build.rs が作る)。",
        "const WESTERN_BEST_FIT",
        "(u16, u8)",
        &entries,
    ))
}
