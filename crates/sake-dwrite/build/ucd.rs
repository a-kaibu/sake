//! Unicode の文字の性質のファイル (guest/ucd/) の書き方。

/// 16 進の符号位置。
fn point(text: &str) -> Result<u32, String> {
    u32::from_str_radix(text.trim(), 16).map_err(|error| format!("{text}: {error}"))
}

/// 中身 `source` の行ごとの、範囲の初めと終わりの文字と、性質の名前。`#` から後ろと空の行は飛ばす。
///
/// # Errors
/// 行が `初め..終わり;性質` か `文字;性質` の書き方と違うか、終わりが初めより前。
pub fn ranges(source: &str) -> Result<Vec<(u32, u32, &str)>, String> {
    let mut ranges = Vec::new();
    for line in source.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (points, name) = line.split_once(';').ok_or_else(|| format!("性質の無い行: {line}"))?;
        let (first, last) = points.split_once("..").unwrap_or((points, points));
        let (first, last) = (point(first)?, point(last)?);
        if last < first {
            return Err(format!("終わりが初めより前の行: {line}"));
        }
        ranges.push((first, last, name.trim()));
    }
    Ok(ranges)
}
