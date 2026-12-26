//! 両端揃えの、文字の広がり方の表 (sake-dwrite-core/src/justify.rs) を、全ての文字を測った Windows 実機の出力 (guest/dwjustset.golden) から作る。
//!
//! 出力の `group` は広げたとき、`squeeze` は縮めたときの、前の「一」の広がり・その文字のずらしと広がり・後の「一」のずらしが同じ文字の範囲
//! (書き方は guest/dwjustset.c)。二つの組の値の組み合わせが、文字の広がり方になる。

/// 広がり方の番号のビットの数。上に文字が入る (sake-dwrite-core/src/justify.rs の `STRETCH_BITS`)。
const STRETCH_BITS: u32 = 3;
/// Unicode の文字の範囲の終わり。
const END: u32 = 0x11_0000;

/// 広げたときの値と縮めたときの値と、広がり方の番号 (sake-dwrite-core/src/justify.rs の `Stretch::numbered`)。
/// 無い組み合わせは 0 番で、一つの字の縁の決まりに合わない文字 (前の文字とまとまる・改行・タブなど)。
const KINDS: [(&str, &str, u32); 6] = [
    ("000000e0,00000000,000001c0,000000e0", "fffffffa,00000000,ffffffcd,fffffffa", 1),
    ("000000e0,000000e0,000001c0,000000e0", "fffffff0,fffffff0,ffffffe0,fffffff0", 2),
    ("00000140,00000080,00000100,00000140", "fffffff0,fffffff0,ffffffe0,fffffff0", 3),
    ("000001c0,00000000,00000000,000001c0", "fffffffa,00000000,ffffffcd,fffffffa", 4),
    ("000001c0,00000000,00000000,000001c0", "ffffffe0,00000000,00000000,ffffffe0", 5),
    ("000001c0,fffffe40,00000000,000001c0", "ffffffe0,00000020,00000000,ffffffe0", 5),
];

/// 値の同じ文字の範囲。
struct Range<'a> {
    first: u32,
    last: u32,
    signs: &'a str,
}

/// 16 進の文字の番号。
fn point(text: &str) -> Result<u32, String> {
    u32::from_str_radix(text, 16).map_err(|_| format!("文字の番号でない: {text}"))
}

/// 出力 `golden` の、`name` で始まる組の範囲の並び (文字の順)。
fn swept<'a>(golden: &'a str, name: &str) -> Result<Vec<Range<'a>>, String> {
    let (mut signs, mut ranges) = (None, Vec::new());
    for line in golden.lines() {
        let Some(listed) = line.strip_prefix(' ') else {
            signs = line.strip_prefix(name).and_then(|rest| rest.strip_prefix(' '));
            continue;
        };
        let Some(signs) = signs else { continue };
        for range in listed.split(',') {
            let (first, last) = range.split_once('-').unwrap_or((range, range));
            ranges.push(Range { first: point(first)?, last: point(last)?, signs });
        }
    }
    ranges.sort_by_key(|range| range.first);
    if ranges.is_empty() || ranges.windows(2).any(|pair| matches!(pair, [one, next] if one.last >= next.first)) {
        return Err(format!("{name} の範囲が無いか、重なっている"));
    }
    Ok(ranges)
}

/// 文字 `at` の入る範囲の値と、値の変わる次の文字。
fn signed<'a>(ranges: &[Range<'a>], at: u32) -> (&'a str, u32) {
    let after = ranges.partition_point(|range| range.last < at);
    match ranges.get(after) {
        Some(range) if range.first <= at => (range.signs, range.last.saturating_add(1)),
        Some(range) => ("", range.first),
        None => ("", END),
    }
}

/// 出力 `golden` から、範囲の初めの文字の下に広がり方の番号を詰めた語の並び (リトルエンディアン) を作る。
///
/// # Errors
/// 範囲の書き方が違うか重なっているか、決まりのどれかに文字が無ければ、その説明。
pub fn generate(golden: &str) -> Result<Vec<u8>, String> {
    let (grown, shrunk) = (swept(golden, "group")?, swept(golden, "squeeze")?);
    let (mut at, mut before, mut table, mut found) = (0, None, Vec::new(), [false; KINDS.len()]);
    while at < END {
        let ((grow, grow_end), (shrink, shrink_end)) = (signed(&grown, at), signed(&shrunk, at));
        let kind = KINDS.iter().position(|(one, other, _)| *one == grow && *other == shrink);
        let mut number = 0;
        for (index, ((_, _, own), found)) in KINDS.iter().zip(&mut found).enumerate() {
            if kind == Some(index) {
                (number, *found) = (*own, true);
            }
        }
        if before != Some(number) {
            table.extend((at << STRETCH_BITS | number).to_le_bytes());
            before = Some(number);
        }
        at = grow_end.min(shrink_end);
    }
    if found.contains(&false) {
        return Err("文字の無い広がり方がある".to_owned());
    }
    Ok(table)
}
