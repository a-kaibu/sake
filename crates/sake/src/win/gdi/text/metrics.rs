//! フォントの計測。Win32 の引数やメモリの形式は持たず、バイトの単位と文字の番号から
//! 幅・高さ・累積幅を決める。
//!
//! 既定のフォント (SYSTEM_FONT) の規則は Windows 実機 (guest/gditext.golden)、メモリの
//! フォントの規則は Windows 実機 (guest/gdifont.golden) で測った。

use super::encoding::{self, Unit};

/// 空でない文字列の高さ。
pub(super) const HEIGHT: u32 = 18;
/// 既定のフォントで測った高さと上がり・下がり・内外の行間・平均と最大の幅・太さ・overhang・digitized aspect (この順)。
pub(super) const METRICS: [u32; 11] = [18, 16, 2, 0, 2, 8, 16, 400, 0, 96, 96];
/// 既定のフォントの TEXTMETRICA のバイト部: first, last, default, break, italic, underlined, struck out, pitch/family, charset。
pub(super) const METRIC_BYTES: [u8; 9] = [0x20, 0xff, 0x80, 0x20, 0, 0, 0, 1, 0x80];

/// 2 バイト文字の幅 (あ・亜・全角の Ａ・全角スペースなど測った全てで 16)。
const DOUBLE: u32 = 16;
/// 0x80 から 0xFF までの単バイトの幅 (ゲストが1バイトずつ測った。lead byte の単独は 16、半角カナは比例)。
const HI_WIDTHS: [u32; 128] = [
    5, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
    8, 8, 7, 7, 6, 8, 9, 7, 7, 7, 7, 7, 8, 9, 7, 7,
    7, 10, 8, 9, 10, 9, 10, 8, 9, 10, 9, 9, 9, 8, 9, 9,
    9, 8, 9, 8, 7, 9, 9, 9, 10, 9, 10, 10, 8, 9, 10, 8,
    7, 10, 8, 9, 9, 11, 9, 9, 9, 11, 9, 9, 9, 9, 6, 5,
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 8, 8, 8,
];
/// ASCII の 32 から 126 までの幅 (ゲストが1文字ずつ測った)。
const WIDTHS: [u32; 95] = [
    6, 7, 8, 8, 8, 13, 9, 5, 6, 6, 11, 11, 5, 11, 5, 5,
    8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 6, 6, 8, 10, 8, 9,
    11, 11, 9, 11, 11, 7, 7, 11, 11, 5, 9, 9, 7, 13, 11, 11,
    7, 11, 8, 9, 7, 11, 9, 11, 7, 7, 8, 4, 9, 4, 5, 8,
    4, 8, 8, 8, 8, 9, 5, 8, 8, 3, 4, 7, 3, 11, 8, 9,
    8, 8, 6, 7, 5, 8, 7, 9, 7, 7, 7, 5, 3, 5, 5,
];
/// 既定のフォントの文字列の計測。
pub(super) struct SystemMeasure {
    /// 文字の幅の和 (文字の間隔は入れない)。
    pub width: u32,
    /// cp932 の文字の単位の数。
    pub chars: u32,
    /// 各バイトまでの累積幅。2 バイト文字の両バイトには同じ値が入る。
    pub cumulative_by_byte: Vec<u32>,
}

/// 1 バイトの幅。制御文字 (0x00-0x1F・0x7F) は `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: ASCII は測った表、0x80-0xFF は測った表 (lead byte の単独は 16)、制御文字は `None` @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn byte_width(byte: u8) -> Option<u32> {
    match byte {
        32..=126 => WIDTHS.get(usize::from(byte.wrapping_sub(32))).copied(),
        0x80..=0xFF => HI_WIDTHS.get(usize::from(byte.wrapping_sub(0x80))).copied(),
        _ => None,
    }
}

/// cp932 の文字の単位の幅。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 2 バイトの単位は 16、1 バイトは測った表。制御文字なら `None` @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn unit_width(unit: Unit) -> Option<u32> {
    if unit.is_double() {
        return Some(DOUBLE);
    }
    byte_width(unit.first())
}

/// 既定のフォントで cp932 の文字列を測る。`cumulative` が true なら各バイトまでの累積幅も作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: 制御文字があれば `None`
/// - 後: 幅の和と文字の数。`cumulative` ならバイトごとの累積幅 @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn measure_system(bytes: &[u8], cumulative: bool) -> Option<SystemMeasure> {
    let mut width = 0u32;
    let mut chars = 0u32;
    let mut at_width = 0u32;
    let mut cumulative_by_byte = Vec::new();
    for unit in encoding::units(bytes) {
        let w = unit_width(unit)?;
        width = width.wrapping_add(w);
        chars = chars.wrapping_add(1);
        if cumulative {
            at_width = at_width.wrapping_add(w);
            for _ in 0..unit.byte_len() {
                cumulative_by_byte.push(at_width);
            }
        }
    }
    Some(SystemMeasure { width, chars, cumulative_by_byte })
}

/// 文字の番号の幅 (GetCharWidth32A・GetCharABCWidthsA の番号)。測った形でなければ `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 1 バイトの番号はそのバイトの幅、cp932 の lead byte と trail byte (0x40-0x7E・0x80-0xFC) の対は 16。制御文字と他は `None` @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn charcode_width(code: u32) -> Option<u32> {
    if code < 0x100 {
        return byte_width(u8::try_from(code).unwrap_or_default());
    }
    if code > 0xffff {
        return None;
    }
    let [lo, hi, ..] = code.to_le_bytes();
    if encoding::is_lead(hi) && encoding::is_trail(lo) {
        return Some(DOUBLE);
    }
    None
}


/// メモリフォントの計測を止めた理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MemfontError {
    /// ASCII (0x20-0x7E) でない文字。
    NonAscii,
    /// フォントの大きさが決まらない。
    Unsized,
    /// 幅の和が大きすぎる。
    Overflow,
    /// グリフのアウトラインが無い。
    NoOutline,
}

/// SHIFTJIS_CHARSET (128) の論理フォントか。
///
/// # 契約
/// - 前: なし
/// - 後: lfCharSet が 128 なら true
/// - 変える: なし
fn shiftjis(logical: &crate::win::gdi::font::Font) -> bool {
    logical.header.get(5).copied().unwrap_or(0).to_le_bytes()[3] == 0x80
}

/// 欠けた文字の幅 (cmap に無い番号を引いて glyph 0 の advance を使う)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 大きさが決まらなければ `Unsized`
/// - 後: glyph 0 の幅
/// - 変える: なし
fn missing_width(ttf: &crate::win::gdi::ttf::Ttf, logical: &crate::win::gdi::font::Font) -> Result<i64, MemfontError> {
    crate::win::gdi::textfont::width(ttf, logical, u32::MAX).ok_or(MemfontError::Unsized)
}

/// 読めた Unicode の番号の幅。
///
/// # 契約
/// - 前: `decoded` は空でない
/// - 拒む: 大きさが決まらなければ `Unsized`
/// - 後: 最初の文字の幅
/// - 変える: なし
fn decoded_width(ttf: &crate::win::gdi::ttf::Ttf, logical: &crate::win::gdi::font::Font, decoded: &[u16]) -> Result<i64, MemfontError> {
    let cp = u32::from(decoded.first().copied().unwrap_or(0));
    crate::win::gdi::textfont::width(ttf, logical, cp).ok_or(MemfontError::Unsized)
}

/// SHIFTJIS_CHARSET の GetCharWidth32A の番号の幅。0x82a0 は cp932 の 82 a0 (あ)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 0xffff を越える番号か制御文字なら `NonAscii`、大きさが決まらなければ `Unsized`
/// - 後: 文字の幅。cp932 として正しくない番号は glyph 0 の幅 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
/// - 変える: なし
fn memfont_sjis_code_width(ttf: &crate::win::gdi::ttf::Ttf, logical: &crate::win::gdi::font::Font, code: u32) -> Result<i64, MemfontError> {
    use crate::win::codepage::cp932::{self, Invalid};
    if code > 0xffff {
        return Err(MemfontError::NonAscii);
    }
    if code < 0x100 {
        let byte = u8::try_from(code).unwrap_or_default();
        if byte < 0x20 || byte == 0x7f {
            return Err(MemfontError::NonAscii);
        }
        if let Ok(decoded) = cp932::decode(&[byte], Invalid::Fail) {
            return decoded_width(ttf, logical, &decoded);
        }
        return missing_width(ttf, logical);
    }
    let [lo, hi, ..] = code.to_le_bytes();
    if encoding::is_lead(hi) && encoding::is_trail(lo)
        && let Ok(decoded) = cp932::decode(&[hi, lo], Invalid::Fail)
    {
        return decoded_width(ttf, logical, &decoded);
    }
    missing_width(ttf, logical)
}

/// メモリフォントの ASCII の範囲の幅。
///
/// # 契約
/// - 前: `first <= last`
/// - 拒む: ASCII でない文字があれば `NonAscii`、大きさが決まらなければ `Unsized`
/// - 後: 両端を含む範囲の幅の列 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
pub(super) fn memfont_width_range(ttf: &crate::win::gdi::ttf::Ttf, logical: &crate::win::gdi::font::Font, first: u32, last: u32) -> Result<Vec<i64>, MemfontError> {
    let mut widths = Vec::new();
    for code in first..=last {
        if shiftjis(logical) {
            widths.push(memfont_sjis_code_width(ttf, logical, code)?);
            continue;
        }
        let byte = u8::try_from(code).map_err(|_| MemfontError::NonAscii)?;
        if byte < 0x20 || byte == 0x7f {
            return Err(MemfontError::NonAscii);
        }
        widths.push(memfont_width(ttf, logical, byte).ok_or(MemfontError::Unsized)?);
    }
    Ok(widths)
}

/// メモリフォントの ASCII の範囲の ABC。
///
/// # 契約
/// - 前: `first <= last`
/// - 拒む: ASCII でない文字があれば `NonAscii`、アウトラインが無ければ `NoOutline`
/// - 後: 両端を含む範囲の ABC の列 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
pub(super) fn memfont_abc_range(ttf: &crate::win::gdi::ttf::Ttf, logical: &crate::win::gdi::font::Font, first: u32, last: u32) -> Result<Vec<(i64, i64, i64)>, MemfontError> {
    let mut widths = Vec::new();
    for code in first..=last {
        let byte = u8::try_from(code).map_err(|_| MemfontError::NonAscii)?;
        if !(0x20..=0x7E).contains(&byte) {
            return Err(MemfontError::NonAscii);
        }
        widths.push(crate::win::gdi::textfont::abc(ttf, logical, u32::from(byte)).ok_or(MemfontError::NoOutline)?);
    }
    Ok(widths)
}

/// メモリフォントの文字列の計測。
pub(super) struct MemfontMeasure {
    /// 文字の幅の和 (文字の間隔を入れる)。
    pub width: i64,
    /// 各バイトまでの累積幅。
    pub cumulative_by_byte: Vec<i64>,
}

/// メモリフォントで測る文字の番号。今は ASCII だけにする。
///
/// # 契約
/// - 前: なし
/// - 拒む: 制御文字なら `NonAscii`
/// - 後: Unicode の番号 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
/// - 変える: なし
fn memfont_unit_code(ttf: &crate::win::gdi::ttf::Ttf, logical: &crate::win::gdi::font::Font, unit: Unit) -> Result<Option<u32>, MemfontError> {
    use crate::win::codepage::cp932::{self, Invalid};
    let first = unit.first();
    if !shiftjis(logical) {
        if unit.is_double() || !(0x20..=0x7e).contains(&first) {
            return Err(MemfontError::NonAscii);
        }
        return Ok(Some(u32::from(first)));
    }
    let mut bytes = vec![first];
    if let Some(trail) = unit.trail() {
        bytes.push(trail);
    }
    let Ok(decoded) = cp932::decode(&bytes, Invalid::Fail) else {
        return Ok(None);
    };
    let cp = u32::from(decoded.first().copied().unwrap_or(0));
    if cp > 0x7f && crate::win::gdi::ttf::glyph_of(ttf, cp) == 0 {
        return Err(MemfontError::NonAscii);
    }
    Ok(Some(cp))
}

/// メモリフォントの文字列の幅。文字の間隔を 1 文字ごとに足す。
///
/// # 契約
/// - 前: なし
/// - 拒む: 制御文字があれば `NonAscii`、大きさが決まらなければ `Unsized`、和が大きすぎれば `Overflow`
/// - 後: 文字列の幅と、各バイトまでの累積幅 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
pub(super) fn measure_memfont(ttf: &crate::win::gdi::ttf::Ttf, logical: &crate::win::gdi::font::Font, bytes: &[u8], extra: i64) -> Result<MemfontMeasure, MemfontError> {
    let mut width = 0i64;
    let mut cumulative_by_byte = Vec::with_capacity(bytes.len());
    for unit in encoding::units(bytes) {
        let base = match memfont_unit_code(ttf, logical, unit)? {
            Some(cp) => crate::win::gdi::textfont::width(ttf, logical, cp).ok_or(MemfontError::Unsized)?,
            None => crate::win::gdi::textfont::metrics(ttf, logical).and_then(|m| m.get(5).copied()).ok_or(MemfontError::Unsized)?,
        };
        let w = memfont_extra(base, extra);
        width = width.checked_add(w).ok_or(MemfontError::Overflow)?;
        for _ in 0..unit.byte_len() {
            cumulative_by_byte.push(width);
        }
    }
    Ok(MemfontMeasure { width, cumulative_by_byte })
}

/// 文字の間隔を足した幅: 負でも 1 を残す (幅 0 の文字は 0 のまま)。
///
/// # 契約
/// - 前: なし
/// - 後: 間隔を足した幅 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
/// - 変える: なし
pub(crate) fn memfont_extra(w: i64, extra: i64) -> i64 {
    w.checked_add(extra).unwrap_or(w).max(w.min(1))
}

/// メモリフォントの 1 文字の幅 (ASCII のバイトから。太字なら 1 を足したもの)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 大きさが決まらなければ `None`
/// - 後: 文字の幅 @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
/// - 変える: なし
pub(super) fn memfont_width(ttf: &crate::win::gdi::ttf::Ttf, logical: &crate::win::gdi::font::Font, byte: u8) -> Option<i64> {
    crate::win::gdi::textfont::width(ttf, logical, u32::from(byte))
}
