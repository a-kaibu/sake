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

/// 文字の順の範囲の並び `ranges` の後ろに `next` を足す。直前の範囲と隣り合って同じ分類なら、一つにする。
pub fn join<'a>(ranges: &mut Vec<(u32, u32, &'a str)>, next: (u32, u32, &'a str)) {
    let (first, last, class) = next;
    match ranges.last_mut() {
        Some((_, end, known)) if *known == class && end.checked_add(1) == Some(first) => *end = last,
        Some(_) | None => ranges.push(next),
    }
}

/// GeneralCategory.txt の中身 `source` の、分類の名前が `initial` で始まる範囲の、文字の順の並び。
///
/// # Errors
/// [`ranges`] の読めない行。
pub fn categories(source: &str, initial: char) -> Result<Vec<(u32, u32, &str)>, String> {
    let mut listed: Vec<_> = ranges(source)?.into_iter().filter(|(_, _, category)| category.starts_with(initial)).collect();
    listed.sort_unstable_by_key(|(first, _, _)| *first);
    Ok(listed)
}
