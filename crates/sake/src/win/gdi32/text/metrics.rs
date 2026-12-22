//! フォントの計測。Win32 の引数やメモリの形式は持たず、バイトの単位と文字の番号から
//! 幅・高さ・累積幅を決める。
//!
//! 既定のフォント (SYSTEM_FONT) の規則は Windows 実機 (guest/gditext.golden)、メモリの
//! フォントの規則は Windows 実機 (guest/gdifont.golden) で測った。
use crate::win::division::floor_div;

use super::encoding::{self, Unit};
use crate::win::kernel32::codepage::cp932::is_lead;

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
    pub cumulative_by_byte: Vec<i64>,
}

/// 1 バイトの幅。制御文字 (0x00-0x1F・0x7F) は `None`。
///
/// # 契約
/// - 拒む: なし
/// - 後: ASCII は測った表、0x80-0xFF は測った表 (lead byte の単独は 16)、制御文字は `None` @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u8) -> Option<u32>)]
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
/// - 拒む: なし
/// - 後: 2 バイトの単位は 16、1 バイトは測った表。制御文字なら `None` @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Unit) -> Option<u32>)]
fn unit_width(unit: Unit) -> Option<u32> {
    if unit.is_double() {
        return Some(DOUBLE);
    }
    byte_width(unit.first())
}

/// 既定のフォントで cp932 の文字列を測る。`cumulative` が true なら各バイトまでの累積幅も作る。
///
/// # 契約
/// - 拒む: 制御文字があれば `None`
/// - 後: 幅の和と文字の数。`cumulative` ならバイトごとの累積幅 @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], bool) -> Option<SystemMeasure>)]
pub(super) fn measure_system(bytes: &[u8], cumulative: bool) -> Option<SystemMeasure> {
    let mut width = 0u32;
    let mut chars = 0u32;
    let mut cumulative_by_byte = Vec::new();
    let mut units = encoding::units(bytes);
    while let Some(unit) = units.read() {
        let w = unit_width(unit)?;
        width = width.wrapping_add(w);
        chars = chars.wrapping_add(1);
        if cumulative {
            for _ in 0..unit.byte_len() {
                cumulative_by_byte.push(i64::from(width));
            }
        }
    }
    Some(SystemMeasure { width, chars, cumulative_by_byte })
}

/// 文字の番号の幅 (GetCharWidth32A・GetCharABCWidthsA の番号)。測った形でなければ `None`。
///
/// # 契約
/// - 拒む: なし
/// - 後: 1 バイトの番号はそのバイトの幅、cp932 の lead byte と trail byte (0x40-0x7E・0x80-0xFC) の対は 16。制御文字と他は `None` @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
pub(super) fn charcode_width(code: u32) -> Option<u32> {
    if code < 0x100 {
        return byte_width(u8::try_from(code).unwrap_or_default());
    }
    if code > 0xffff {
        return None;
    }
    let [lo, hi, ..] = code.to_le_bytes();
    if is_lead(hi) && encoding::is_trail(lo) {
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

/// 欠けた文字の幅 (cmap に無い番号を引いて glyph 0 の advance を使う)。
///
/// # 契約
/// - 拒む: 大きさが決まらなければ `Unsized`
/// - 後: glyph 0 の幅
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&crate::win::gdi32::text::ttf::Ttf, &crate::win::gdi32::text::font::Font) -> Result<i64, MemfontError>)]
fn missing_width(ttf: &crate::win::gdi32::text::ttf::Ttf, logical: &crate::win::gdi32::text::font::Font) -> Result<i64, MemfontError> {
    crate::win::gdi32::text::truetype::width(ttf, logical, u32::MAX).ok_or(MemfontError::Unsized)
}

/// 読めた Unicode の番号の幅。
///
/// # 契約
/// - 前: `decoded` は空でない
/// - 拒む: 大きさが決まらなければ `Unsized`
/// - 後: 最初の文字の幅
/// - 変える: なし
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&crate::win::gdi32::text::ttf::Ttf, &crate::win::gdi32::text::font::Font, &[u16]) -> Result<i64, MemfontError>)]
fn decoded_width(ttf: &crate::win::gdi32::text::ttf::Ttf, logical: &crate::win::gdi32::text::font::Font, decoded: &[u16]) -> Result<i64, MemfontError> {
    let cp = u32::from(decoded.first().copied().unwrap_or(0));
    crate::win::gdi32::text::truetype::width(ttf, logical, cp).ok_or(MemfontError::Unsized)
}

/// SHIFTJIS_CHARSET の GetCharWidth32A の番号の幅。0x82a0 は cp932 の 82 a0 (あ)。
///
/// # 契約
/// - 拒む: 0xffff を越える番号か制御文字なら `NonAscii`、大きさが決まらなければ `Unsized`
/// - 後: 文字の幅。cp932 として正しくない番号は glyph 0 の幅 @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&crate::win::gdi32::text::ttf::Ttf, &crate::win::gdi32::text::font::Font, u32) -> Result<i64, MemfontError>)]
fn memfont_sjis_code_width(ttf: &crate::win::gdi32::text::ttf::Ttf, logical: &crate::win::gdi32::text::font::Font, code: u32) -> Result<i64, MemfontError> {
    use crate::win::kernel32::codepage::cp932::{self, Invalid};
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
    if is_lead(hi) && encoding::is_trail(lo)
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
/// - 後: 両端を含む範囲の幅の列 @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::guests gdifont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&crate::win::gdi32::text::ttf::Ttf, &crate::win::gdi32::text::font::Font, u32, u32) -> Result<Vec<i64>, MemfontError>)]
pub(super) fn memfont_width_range(ttf: &crate::win::gdi32::text::ttf::Ttf, logical: &crate::win::gdi32::text::font::Font, first: u32, last: u32) -> Result<Vec<i64>, MemfontError> {
    let mut widths = Vec::new();
    for code in first..=last {
        if logical.is_shiftjis() {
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
/// - 後: 両端を含む範囲の ABC の列 @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::guests gdifont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&crate::win::gdi32::text::ttf::Ttf, &crate::win::gdi32::text::font::Font, u32, u32) -> Result<Vec<(i64, i64, i64)>, MemfontError>)]
pub(super) fn memfont_abc_range(ttf: &crate::win::gdi32::text::ttf::Ttf, logical: &crate::win::gdi32::text::font::Font, first: u32, last: u32) -> Result<Vec<(i64, i64, i64)>, MemfontError> {
    let mut widths = Vec::new();
    for code in first..=last {
        let byte = u8::try_from(code).map_err(|_| MemfontError::NonAscii)?;
        if !(0x20..=0x7E).contains(&byte) {
            return Err(MemfontError::NonAscii);
        }
        widths.push(crate::win::gdi32::text::truetype::abc(ttf, logical, u32::from(byte)).ok_or(MemfontError::NoOutline)?);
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
/// - 拒む: 制御文字なら `NonAscii`
/// - 後: Unicode の番号 @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&crate::win::gdi32::text::ttf::Ttf, &crate::win::gdi32::text::font::Font, Unit) -> Result<Option<u32>, MemfontError>)]
fn memfont_unit_code(ttf: &crate::win::gdi32::text::ttf::Ttf, logical: &crate::win::gdi32::text::font::Font, unit: Unit) -> Result<Option<u32>, MemfontError> {
    use crate::win::kernel32::codepage::cp932::{self, Invalid};
    let first = unit.first();
    if !logical.is_shiftjis() {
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
    if cp > 0x7f && crate::win::gdi32::text::ttf::glyph_of(ttf, cp) == 0 {
        return Err(MemfontError::NonAscii);
    }
    Ok(Some(cp))
}


/// 不正な cp932 の単位が置き換え文字 (U+30FB) になったときの、font linking 側の幅。
/// 論理フォントの高さ 1 から 256 までを実機で測った太さ 400 の幅 (正の高さ)。
/// 太さ 700 以上では 1 を足す。実測は target/memfont-link-sweep-256.txt。
const LINKED_INVALID_POSITIVE: [u8; 256] = [
    2, 2, 2, 2, 2, 3, 3, 4, 4, 4, 4, 5, 5, 6, 6, 8,
    7, 8, 8, 8, 9, 9, 9, 10, 10, 11, 11, 11, 12, 13, 14, 14,
    15, 15, 16, 15, 16, 17, 17, 18, 18, 19, 19, 19, 20, 20, 21, 21,
    21, 21, 22, 22, 23, 24, 24, 24, 25, 25, 26, 26, 27, 27, 27, 28,
    29, 29, 29, 30, 30, 31, 31, 32, 32, 33, 33, 34, 34, 34, 35, 35,
    36, 36, 37, 37, 37, 38, 39, 39, 39, 40, 40, 41, 41, 41, 42, 43,
    43, 44, 44, 44, 44, 45, 46, 46, 47, 47, 47, 48, 49, 49, 49, 49,
    50, 51, 51, 51, 52, 52, 53, 53, 54, 54, 54, 55, 55, 56, 56, 57,
    57, 58, 58, 58, 59, 59, 60, 61, 61, 61, 61, 61, 62, 63, 63, 64,
    64, 64, 64, 65, 66, 66, 66, 67, 67, 68, 69, 69, 69, 69, 70, 71,
    71, 72, 72, 72, 73, 73, 74, 74, 75, 75, 75, 76, 77, 77, 78, 78,
    78, 78, 79, 80, 80, 81, 81, 81, 82, 82, 83, 83, 84, 84, 84, 85,
    85, 86, 87, 87, 87, 87, 88, 89, 89, 89, 90, 90, 91, 91, 92, 92,
    92, 93, 93, 94, 94, 95, 95, 96, 96, 97, 97, 98, 98, 98, 99, 99,
    100, 100, 101, 101, 101, 102, 102, 102, 103, 103, 104, 104, 104, 105, 105, 106,
    107, 107, 107, 108, 108, 109, 109, 109, 110, 110, 111, 112, 112, 112, 113, 113,
];
/// 同じ幅の負の高さの表。実測は target/memfont-link-sweep-neg256.txt。
const LINKED_INVALID_NEGATIVE: [u8; 256] = [
    2, 2, 2, 3, 4, 4, 5, 5, 6, 8, 8, 8, 9, 9, 10, 11,
    11, 12, 14, 14, 15, 15, 17, 17, 18, 19, 19, 20, 21, 21, 22, 22,
    24, 24, 25, 25, 26, 27, 28, 29, 29, 30, 31, 31, 32, 33, 34, 34,
    35, 36, 37, 37, 38, 39, 39, 40, 41, 41, 43, 43, 44, 44, 45, 46,
    47, 47, 49, 49, 49, 50, 51, 51, 53, 53, 54, 54, 55, 56, 57, 57,
    58, 59, 60, 61, 61, 61, 62, 63, 64, 64, 65, 66, 66, 67, 68, 69,
    69, 69, 71, 72, 72, 73, 74, 74, 75, 75, 77, 78, 78, 78, 80, 80,
    81, 81, 82, 83, 84, 84, 85, 86, 87, 87, 88, 89, 90, 90, 91, 92,
    92, 93, 94, 95, 96, 97, 97, 98, 98, 99, 100, 101, 101, 102, 102, 103,
    104, 104, 105, 106, 107, 108, 108, 109, 109, 110, 111, 112, 112, 114, 114, 115,
    115, 116, 117, 117, 118, 119, 120, 121, 121, 122, 122, 123, 124, 125, 126, 127,
    127, 128, 128, 129, 130, 131, 131, 132, 133, 134, 134, 135, 135, 136, 137, 138,
    138, 139, 140, 141, 141, 142, 142, 143, 144, 145, 146, 146, 147, 148, 148, 149,
    150, 151, 151, 152, 153, 154, 154, 155, 155, 157, 157, 158, 158, 159, 160, 161,
    161, 162, 163, 164, 164, 165, 165, 166, 167, 168, 169, 169, 170, 171, 171, 172,
    173, 173, 174, 175, 176, 176, 177, 178, 178, 179, 180, 181, 181, 182, 183, 184,
];
/// 不正な cp932 の単位の font linking 側の幅。高さ 0 は -18 と同じにする。
///
/// 実機では置き換え文字の幅は埋め込んだフォントではなくリンク先のフォントの hinted な幅に
/// なる。高さ 1 から 256 までは表が実測と一致する。257 以上は測っていないので、256 の幅の
/// 比で伸ばす近似にする。太字の合成では 1 を足す (実機: target/memfont-link-sweep-256.txt)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 論理フォントの高さと太さに対応する幅
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&crate::win::gdi32::text::font::Font) -> i64)]
fn linked_invalid_width(logical: &crate::win::gdi32::text::font::Font) -> i64 {
    let height = logical.effective_height();
    let negative = height < 0;
    let magnitude = i64::from(height).abs();
    let table = if negative { &LINKED_INVALID_NEGATIVE } else { &LINKED_INVALID_POSITIVE };
    let base = if magnitude <= 256 {
        i64::from(table.get(usize::try_from(magnitude.saturating_sub(1)).unwrap_or(0)).copied().unwrap_or(0))
    } else {
        // 測った範囲の外: 256 の幅の比で伸ばす。半分は上に丸める。
        let end = i64::from(*table.last().unwrap_or(&0));
        floor_div(magnitude.saturating_mul(end).saturating_mul(2).saturating_add(256), 512)
    };
    base.saturating_add(i64::from(logical.is_bold()))
}

/// メモリフォントの文字列の幅。文字の間隔を 1 文字ごとに足す。
///
/// # 契約
/// - 拒む: 制御文字があれば `NonAscii`、大きさが決まらなければ `Unsized`、和が大きすぎれば `Overflow`
/// - 後: 文字列の幅と、各バイトまでの累積幅 @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::guests gdifont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&crate::win::gdi32::text::ttf::Ttf, &crate::win::gdi32::text::font::Font, &[u8], i64, bool) -> Result<MemfontMeasure, MemfontError>)]
pub(super) fn measure_memfont(ttf: &crate::win::gdi32::text::ttf::Ttf, logical: &crate::win::gdi32::text::font::Font, bytes: &[u8], extra: i64, cumulative: bool) -> Result<MemfontMeasure, MemfontError> {
    let mut width = 0i64;
    let mut cumulative_by_byte = if cumulative { Vec::with_capacity(bytes.len()) } else { Vec::new() };
    let mut units = encoding::units(bytes);
    while let Some(unit) = units.read() {
        let base = match memfont_unit_code(ttf, logical, unit)? {
            Some(cp) => crate::win::gdi32::text::truetype::width(ttf, logical, cp).ok_or(MemfontError::Unsized)?,
            None => linked_invalid_width(logical),
        };
        let w = memfont_extra(base, extra);
        width = width.checked_add(w).ok_or(MemfontError::Overflow)?;
        if cumulative {
            for _ in 0..unit.byte_len() {
                cumulative_by_byte.push(width);
            }
        }
    }
    Ok(MemfontMeasure { width, cumulative_by_byte })
}

/// 文字の間隔を足した幅: 負でも 1 を残す (幅 0 の文字は 0 のまま)。
///
/// # 契約
/// - 後: 間隔を足した幅 @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64, i64) -> i64)]
pub(crate) fn memfont_extra(w: i64, extra: i64) -> i64 {
    w.checked_add(extra).unwrap_or(w).max(w.min(1))
}

/// メモリフォントの 1 文字の幅 (ASCII のバイトから。太字なら 1 を足したもの)。
///
/// # 契約
/// - 拒む: 大きさが決まらなければ `None`
/// - 後: 文字の幅 @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&crate::win::gdi32::text::ttf::Ttf, &crate::win::gdi32::text::font::Font, u8) -> Option<i64>)]
pub(super) fn memfont_width(ttf: &crate::win::gdi32::text::ttf::Ttf, logical: &crate::win::gdi32::text::font::Font, byte: u8) -> Option<i64> {
    crate::win::gdi32::text::truetype::width(ttf, logical, u32::from(byte))
}

/// GetTextExtentExPointA の、累積の幅 `widths` のうち最大の幅 `most` に収まる文字のバイトの数。
///
/// # 契約
/// - 拒む: なし
/// - 後: 初めから続けて `most` 以下の幅の数。符号付きで負の `most` なら 0 @kani(gdi_fitted_count) @test(sake::guests gditext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[i64], u32) -> u32)]
pub(in crate::win::gdi32) fn fitted(widths: &[i64], most: u32) -> u32 {
    if most.cast_signed() < 0 {
        return 0;
    }
    let mut count = 0u32;
    for width in widths {
        if *width > i64::from(most) {
            break;
        }
        count = count.saturating_add(1);
    }
    count
}
