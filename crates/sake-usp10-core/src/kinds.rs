//! 文字の種類の表: 文字ごとの SCRIPT_ANALYSIS の種類の番号と、改行の種類。
//!
//! 表は build.rs が Windows 実機の出力 (guest/usptable.golden) から作る (build/usptable.rs)。測った範囲は U+0000 から U+00FF と、
//! コードページ 932 の全ての文字。

include!(concat!(env!("OUT_DIR"), "/character_kinds_table.rs"));

/// 文字の向きの種類 (Unicode の双方向の種類のうち、数字の扱いを分けるもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// 強い左から右の文字 (L)。
    Letter,
    /// 数字 (EN)。
    Digit,
    /// 数字の前後に続いて数字になる記号 (ET)。
    Terminator,
    /// 数字に挟まれた並びが数字になる記号 (ES)。
    Sign,
    /// 数字に挟まれた一つが数字になる記号 (CS)。
    Separator,
    /// 段落の区切り (B)。
    Paragraph,
    /// 部分の区切り (S)。
    Segment,
    /// 見えない制御文字 (BN)。
    Silent,
    /// 他の空白と記号 (WS と ON)。
    Neutral,
}

/// 一つの文字の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    /// SCRIPT_ANALYSIS の eScript。
    pub script: u8,
    /// 改行の種類 (表 `FOLLOWING` の行と列)。
    line: u8,
    /// 向きの種類。
    pub way: Way,
}

/// 文字 `unit` の種類。
///
/// # 契約
/// - 拒む: 測った範囲の外の文字なら `None`
/// - 後: 文字の入る範囲の種類 @test(the_ranges_cover_the_measured_characters) @test(sake::guests uspitem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(u16) -> Option<Kind>)]
pub fn kind_of(unit: u16) -> Option<Kind> {
    let after = RANGES.partition_point(|range| range.1 < unit);
    let &(first, _, script, line, way) = RANGES.get(after)?;
    let way = *WAYS.get(usize::from(way))?;
    (first <= unit).then_some(Kind { script, line, way })
}

/// 改行の種類 `before` の文字の直後の、改行の種類 `line` の文字の SCRIPT_LOGATTR。`before` が `None` なら先頭の文字。
///
/// # 契約
/// - 拒む: 表に無い種類なら `None`
/// - 後: 先頭の文字は `LEADING`、他は二つの種類の組の `FOLLOWING` @kani(usp10_break_attributes) @test(sake::guests uspitem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(Option<usize>, usize) -> Option<u8>)]
pub fn attribute(before: Option<usize>, line: usize) -> Option<u8> {
    let row = match before {
        None => &LEADING,
        Some(before) => FOLLOWING.get(before)?,
    };
    row.get(line).copied()
}

/// 並びの文字ごとの SCRIPT_LOGATTR。
///
/// 答えは、その文字と直前の文字の改行の種類だけで決まる (空白を挟んでも、空白の種類の行だけを見る)。
///
/// # 契約
/// - 拒む: 測っていない文字を含めば `None`
/// - 後: 先頭の文字は `LEADING`、他は直前の文字との組の `FOLLOWING` @test(sake::guests uspitem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(&[u16]) -> Option<Vec<u8>>)]
pub fn breaks(units: &[u16]) -> Option<Vec<u8>> {
    let mut found = Vec::with_capacity(units.len());
    let mut before: Option<usize> = None;
    for &unit in units {
        let line = usize::from(kind_of(unit)?.line);
        found.push(attribute(before, line)?);
        before = Some(line);
    }
    Some(found)
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
