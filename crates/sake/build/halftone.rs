//! 中間調のパレット (CreateHalftonePalette) の表を Windows 実機の出力 guest/halftone.golden から作る。

use std::fmt::Write as _;

use crate::indexed::{MARK, hex, value_error};

/// guest/halftone.golden の `entry=I rgbf=0xRRGGBBFF` の行を、節の見出し `NAME made=` ごとに PALETTEENTRY の 4 バイト
/// (小さい方から赤・緑・青・旗) の値にして読む。番号が 0 から順でなければ失敗。
fn halftone_sections(golden: &str) -> Result<Vec<Vec<u32>>, String> {
    let mut sections: Vec<Vec<u32>> = Vec::new();
    for line in golden.lines() {
        if line.contains(" made=") {
            sections.push(Vec::new());
            continue;
        }
        let Some(rest) = line.strip_prefix("entry=") else {
            continue;
        };
        let (index, rgbf) = rest.split_once(" rgbf=").ok_or_else(|| format!("rgbf の無い項目の行: {line}"))?;
        let section = sections.last_mut().ok_or_else(|| format!("節の前の項目の行: {line}"))?;
        if usize::try_from(hex(index)?).map_err(|error| error.to_string())? != section.len() {
            return Err(format!("順でない項目の番号: {line}"));
        }
        let [red, green, blue, flags] = hex(rgbf)?.to_be_bytes();
        section.push(u32::from_le_bytes([red, green, blue, flags]));
    }
    Ok(sections)
}

/// guest/halftone.golden から中間調のパレット (CreateHalftonePalette) の項目 `HALFTONE_ENTRIES` を作る。画面の DC と
/// NULL の DC の二つの節が無いか、二つの項目が違うか、項目の数が `entries=` の行と違えば失敗。
pub fn generate(golden: &str) -> Result<String, String> {
    let sections = halftone_sections(golden)?;
    let [screen, null] = <[Vec<u32>; 2]>::try_from(sections).map_err(|sections| format!("節が二つでない: {}", sections.len()))?;
    if screen != null {
        return Err("画面の DC と NULL の DC で項目が違う".to_owned());
    }
    let count = golden.lines().find_map(|line| line.strip_prefix("entries=")).ok_or("entries= の行が無い")?;
    let (count, error) = value_error(count)?;
    if error != MARK || usize::try_from(count).map_err(|error| error.to_string())? != screen.len() {
        return Err(format!("項目の数 {count} と読んだ項目 {} が違うか、最後のエラーを変える", screen.len()));
    }
    let listed: Vec<String> = screen.iter().map(|entry| format!("{entry:#010x}")).collect();
    let mut out = String::new();
    writeln!(out, "/// Windows 実機で測った中間調のパレット (CreateHalftonePalette) の項目 (guest/halftone.golden から build.rs が作る。画面の DC と NULL の DC で同じ)。").map_err(|error| error.to_string())?;
    writeln!(out, "pub const HALFTONE_ENTRIES: [u32; {}] = [{}];", screen.len(), listed.join(", ")).map_err(|error| error.to_string())?;
    Ok(out)
}

