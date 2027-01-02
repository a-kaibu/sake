//! GetGlyphs の表 (src/analysis/glyphs/) を、Unicode の GeneralCategory.txt の結合する記号 (M) の範囲と、BidiMirroring.txt の鏡の字の組から作る。

use sake_tablegen::table;

use crate::ucd;

/// GeneralCategory.txt の中身 `source` の、結合する記号の範囲の表の Rust のソース。
///
/// # Errors
/// [`ucd::ranges`] の読めない行。
pub fn marks(source: &str) -> Result<String, String> {
    let mut listed = ucd::ranges(source)?.into_iter().filter(|(_, _, category)| category.starts_with('M')).collect::<Vec<_>>();
    listed.sort_unstable_by_key(|(first, _, _)| *first);
    let mut ranges: Vec<(u32, u32, &str)> = Vec::new();
    for (first, last, _) in listed {
        ucd::join(&mut ranges, (first, last, "M"));
    }
    let rows: Vec<String> = ranges.iter().map(|(first, last, _)| format!("({first:#x}, {last:#x})")).collect();
    Ok(table("結合する記号の、文字の順の範囲 (初め、終わり)。", "static MARKS", "(u32, u32)", &rows))
}

/// BidiMirroring.txt の中身 `source` の、鏡の字の組の表の Rust のソース。
///
/// # Errors
/// [`ucd::ranges`] の読めない行と、鏡の字が 16 進でない行。
pub fn mirrors(source: &str) -> Result<String, String> {
    let mut listed = Vec::new();
    for (first, _, mirror) in ucd::ranges(source)? {
        let mirror = u32::from_str_radix(mirror, 16).map_err(|error| format!("{mirror}: {error}"))?;
        listed.push((first, mirror));
    }
    listed.sort_unstable();
    let rows: Vec<String> = listed.iter().map(|(own, mirror)| format!("({own:#x}, {mirror:#x})")).collect();
    Ok(table("鏡の字の、文字の順の組 (文字、鏡の字)。", "static MIRRORS", "(u32, u32)", &rows))
}
