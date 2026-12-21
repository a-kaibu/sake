//! システムのフォント: 機械のフォントのファイル ([`crate::run::MachineFont`]) の面を名前で選び、輪郭の寸法 (hmtx・OS/2・head) を
//! 大きさに比べて寸法を引く。
//!
//! Windows 実機 (guest/sysfont.golden、msgothic.ttc の MS Gothic・MS PGothic・MS UI Gothic) で測った寸法に従う。
//! 太字・斜体の合成と、測っていない形の面は `SystemError` で断る。

use super::font::Font;
use super::sysface::{CharRange, Face, FontFile, Panose};
use crate::end::{End, Unsupported};
use crate::run::{CodePage, MachineFont};
use crate::win::kernel32::codepage::wide;
use crate::win::kernel32::ctype::upper;

/// 機械のフォントの面 (Gdi の system のファイルの添字と、その中の面の添字)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemFace {
    /// ファイルの添字。
    pub file: usize,
    /// ファイルの中の面の添字。
    pub face: usize,
}

/// システムのフォントの寸法を引けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemError {
    /// 面かファイルが無い (Gdi の表の誤り)。
    NoFace,
    /// 高さが 0 か、正の高さで行の高さが em と違う面 (測っていない)、寸法が 32 ビットに収まらない。
    Unsized,
    /// 斜体か、太さ 700 でない太字の合成 (測っていない)。
    Styled,
    /// 文字が面の対応 (cmap) に無い。
    MissingGlyph,
    /// 輪郭を読めないか、走査変換できない。
    Undrawable,
    /// 測っていない形 (面と違う太さ・下線・打ち消し線・PANOSE・文字の範囲)。
    Unmeasured,
}

/// 機械のフォントのファイルを読む。
///
/// # 契約
/// - 拒む: 読めないファイルがあれば `Unsupported::MachineFont` (ファイルの名前)
/// - 後: 与えた順のファイルの面 @test(the_pgothic_dialog_font_has_measured_base_units)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[MachineFont]) -> Result<Vec<FontFile>, End>)]
pub(in crate::win) fn load(fonts: &[MachineFont<'_>]) -> Result<Vec<FontFile>, End> {
    let mut files = Vec::new();
    for font in fonts {
        files.push(FontFile::parse(font.bytes).ok_or_else(|| End::Unsupported(Unsupported::MachineFont(font.name.to_owned())))?);
    }
    Ok(files)
}

/// 名前 `face` (既定の ANSI コードページ `code_page` のバイト、最初の NUL まで) の機械のフォントの面。
///
/// # 契約
/// - 拒む: 空の名前、コードページで読めない名前、どの面の名前 1 の綴り (全ての言語) とも LCMAP_UPPERCASE の写しで一致しなければ `None`
/// - 後: ファイルの順・面の順で最初に一致する面 @test(the_pgothic_dialog_font_has_measured_base_units)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[FontFile], &[u8], CodePage) -> Option<SystemFace>)]
pub(super) fn find(files: &[FontFile], face: &[u8], code_page: CodePage) -> Option<SystemFace> {
    let name = face.split(|&byte| byte == 0).next().unwrap_or_default();
    if name.is_empty() {
        return None;
    }
    let want: Vec<u16> = wide(name, code_page)?.into_iter().map(upper).collect();
    for (file, font) in files.iter().enumerate() {
        for (index, candidate) in font.faces.iter().enumerate() {
            if candidate.names.iter().any(|spelled| spelled.len() == want.len() && spelled.iter().zip(&want).all(|(have, want)| upper(*have) == *want)) {
                return Some(SystemFace { file, face: index });
            }
        }
    }
    None
}

/// 論理フォントの高さ `height` (lfHeight) の em の画素の数。
///
/// # 契約
/// - 拒む: 0 か、正の高さで行の高さ (usWinAscent + usWinDescent) が em の単位と違う面なら `None`
/// - 後: 負の高さはその大きさ、正の高さ (行の高さ) は行の高さ = em の面ではその大きさ @kani(gdi_system_ppem)
///
/// 篩型で絞らない: 高さはどの値でも (符号で分けるだけ)
#[flux_rs::spec(fn(i32, bool) -> Option<u32>)]
pub(super) const fn ppem(height: i32, line_is_em: bool) -> Option<u32> {
    if height < 0 {
        Some(height.unsigned_abs())
    } else if height > 0 && line_is_em {
        Some(height.cast_unsigned())
    } else {
        None
    }
}

/// システムのフォントの GetTextMetricsA の寸法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    /// tmHeight (em の画素の数)。
    pub height: i32,
    /// tmAscent。
    pub ascent: i32,
    /// tmDescent (tmHeight - tmAscent)。
    pub descent: i32,
    /// tmAveCharWidth。
    pub average: i32,
    /// tmMaxCharWidth。
    pub maximum: i32,
    /// tmWeight。
    pub weight: i32,
    /// tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar。
    pub chars: [u8; 4],
    /// tmPitchAndFamily。
    pub pitch_and_family: u8,
    /// tmCharSet (頼んだ lfCharSet)。
    pub charset: u8,
    /// OS/2 の文字の範囲 (TEXTMETRICW の文字を [`wide_chars`] で決める)。
    pub char_range: CharRange,
}

/// FW_BOLD。普通の太さの面を太らせる太さのうち、測ったもの。
const FW_BOLD: u32 = 700;
/// FW_NORMAL (usWeightClass の値)。
const FW_NORMAL: u16 = 400;
/// ANSI_CHARSET。
const ANSI_CHARSET: u8 = 0;
/// SHIFTJIS_CHARSET。
const SHIFTJIS_CHARSET: u8 = 0x80;

/// em の単位の値 `units` を em の画素の数 `ppem` の大きさの画素にする (半分は切り上げ)。
///
/// Windows 実機 (guest/sysfont.golden): 送り幅・tmAscent・tmAveCharWidth・tmMaxCharWidth は全て
/// (値 × ppem + unitsPerEm / 2) / unitsPerEm の切り捨て。
///
/// # 契約
/// - 拒む: unitsPerEm が 0 か、32 ビットに収まらなければ `None`
/// - 後: (`units` × `ppem` + `upm` / 2) / `upm` @kani(gdi_system_scaled) @test(sake::guests sysfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (掛けて割るだけ、溢れは `None`)
#[flux_rs::spec(fn(u32, u32, u16) -> Option<i32>)]
pub(super) fn scaled(units: u32, ppem: u32, upm: u16) -> Option<i32> {
    let upm = u32::from(upm);
    let value = units.checked_mul(ppem)?.checked_add(upm.checked_div(2)?)?.checked_div(upm)?;
    i32::try_from(value).ok()
}

/// tmPitchAndFamily: PANOSE の (bFamilyType, bSerifStyle) と等幅か。
///
/// Windows 実機 (guest/sysfont.golden): 文字と表示 (2)・普通のゴシック (11) の面は、等幅なら FF_MODERN、
/// そうでなければ FF_SWISS に TMPF_FIXED_PITCH (可変の印) を付け、どちらも TMPF_VECTOR と TMPF_TRUETYPE を付ける。
/// 文字と表示 (2)・飾りの形の指定の無い (0) 等幅の面 (guest/fontfilew.ja-golden の kz) は FF_DONTCARE に TMPF_VECTOR と
/// TMPF_TRUETYPE。日本語版 Windows (コードページ 932、guest/outlinetm.ja-golden) では、可変の幅のゴシックの面も FF_MODERN。
///
/// # 契約
/// - 拒む: (2, 11) と等幅の (2, 0) の他は測っていないので `None`
/// - 後: (2, 11) は等幅なら 0x36、そうでなければ 932 で 0x37・1252 で 0x27。等幅の (2, 0) は 0x06 @kani(gdi_system_pitch_and_family) @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows) @test(sake::guests outlinetm_matches_japanese_windows)
///
/// 篩型で絞らない: 整数は表を引くだけ
#[flux_rs::spec(fn(Panose, bool, CodePage) -> Option<u8>)]
pub(in crate::win::gdi32) const fn pitch_and_family(panose: Panose, fixed: bool, code_page: CodePage) -> Option<u8> {
    /// TMPF_FIXED_PITCH (立っていれば可変の幅)。
    const VARIABLE: u8 = 0x01;
    /// TMPF_VECTOR と TMPF_TRUETYPE。
    const OUTLINE: u8 = 0x02 | 0x04;
    /// FF_SWISS。
    const SWISS: u8 = 0x20;
    /// FF_MODERN。
    const MODERN: u8 = 0x30;
    match (panose.family, panose.serif, fixed, code_page) {
        (2, 11, true, _) => Some(MODERN | OUTLINE),
        (2, 11, false, CodePage::Japanese) => Some(MODERN | OUTLINE | VARIABLE),
        (2, 11, false, CodePage::Western) => Some(SWISS | OUTLINE | VARIABLE),
        (2, 0, true, _) => Some(OUTLINE),
        _ => None,
    }
}

/// tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar: OS/2 の (usFirstCharIndex, usLastCharIndex) から。
///
/// # 契約
/// - 拒む: usFirstCharIndex が 0 でないか usLastCharIndex が 0xFF より小さい面は測っていないので `None`
/// - 後: 0・0xFF・既定の文字・2。既定の文字は 1252 なら 1 (Windows 実機 guest/sysfont.golden)、932 なら 0xA5 (U+FF65 の
///   バイト、guest/outlinetm.ja-golden) @kani(gdi_system_chars) @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests outlinetm_matches_japanese_windows)
///
/// 篩型で絞らない: 整数は比べるだけ
#[flux_rs::spec(fn(CharRange, CodePage) -> Option<[u8; 4]>)]
pub(super) const fn chars(range: CharRange, code_page: CodePage) -> Option<[u8; 4]> {
    if range.first != 0 || range.last < 0xFF {
        return None;
    }
    let default = match code_page {
        CodePage::Japanese => 0xA5,
        CodePage::Western => 1,
    };
    Some([0, 0xFF, default, 2])
}

/// TEXTMETRICW の tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar: OS/2 の (usFirstCharIndex, usLastCharIndex)・頼んだ文字集合・既定のコードページから。
///
/// Windows 実機 (guest/fontfilew.ja-golden の SHIFTJIS_CHARSET を頼んだ ＭＳ ゴシック と kz、guest/outlinetm.ja-golden の ANSI_CHARSET も頼んだ三つの面): 最初と最後は OS/2 のまま、
/// 既定の文字は 932 なら U+FF65、区切りの文字は最初が 0 なら 2、0x20 なら 0x20。コードページ 1252 の Windows で測った最初が 0 の面の既定の文字は 1。
///
/// # 契約
/// - 拒む: ANSI_CHARSET と SHIFTJIS_CHARSET の他の文字集合、最初が 0 と (932 の) 0x20 でない面は測っていないので `None`
/// - 後: (最初, 最後, 既定, 区切り) @kani(gdi_system_wide_chars) @test(sake::guests fontfilew_matches_japanese_windows) @test(sake::guests outlinetm_matches_japanese_windows)
///
/// 篩型で絞らない: 整数は比べるだけ
#[flux_rs::spec(fn(CharRange, u8, CodePage) -> Option<[u16; 4]>)]
pub(in crate::win::gdi32) const fn wide_chars(range: CharRange, charset: u8, code_page: CodePage) -> Option<[u16; 4]> {
    if !matches!(charset, ANSI_CHARSET | SHIFTJIS_CHARSET) {
        return None;
    }
    let (default, brk) = match (range.first, code_page) {
        (0, CodePage::Japanese) => (0xFF65, 2),
        (0x20, CodePage::Japanese) => (0xFF65, 0x20),
        (0, CodePage::Western) => (1, 2),
        _ => return None,
    };
    Some([range.first, range.last, default, brk])
}

/// 面 `face`。
///
/// # 契約
/// - 拒む: 面が無ければ `NoFace`
/// - 後: 添字の面
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace) -> Result<&Face, SystemError>)]
pub(super) fn face_of(files: &[FontFile], face: SystemFace) -> Result<&Face, SystemError> {
    files.get(face.file).and_then(|file| file.faces.get(face.face)).ok_or(SystemError::NoFace)
}

/// 面と大きさ: 論理フォント `logical` の面と em の画素の数。
///
/// # 契約
/// - 拒む: 面が無い (`NoFace`)、斜体と太さ 700 でない太字 (`Styled`)、[`ppem`] の拒む高さ (`Unsized`)
/// - 後: (面, em の画素の数) @test(sake::guests sysfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font) -> Result<(&Face, u32), SystemError>)]
pub(super) fn sized<'a>(files: &'a [FontFile], face: SystemFace, logical: &Font) -> Result<(&'a Face, u32), SystemError> {
    let found = face_of(files, face)?;
    if logical.is_italic() || (logical.is_bold() && logical.weight() != FW_BOLD) {
        return Err(SystemError::Styled);
    }
    let size = ppem(logical.effective_height(), found.line_is_em()).ok_or(SystemError::Unsized)?;
    Ok((found, size))
}

/// 太字の合成で広がる幅 (画素): 太さ 700 は 1、他は 0。
///
/// # 契約
/// - 後: 太さ 700 なら 1、他は 0 @test(sake::guests fonttrial::the_default_host_matches_windows) @test(sake::guests outlinetm_matches_japanese_windows)
///
/// 篩型で絞らない: 論理フォントはどの値でも (太さを比べるだけ)
#[flux_rs::spec(fn(&Font) -> i32)]
const fn emboldened(logical: &Font) -> i32 {
    if logical.is_bold() { 1 } else { 0 }
}

/// 面 `face` の文字 `code` (Unicode の符号位置) のグリフの番号。
///
/// # 契約
/// - 拒む: 文字が面の対応に無ければ `MissingGlyph`
/// - 後: cmap のグリフの番号 @test(the_pgothic_advances_follow_hmtx)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Face, u32) -> Result<u16, SystemError>)]
pub(super) fn glyph_of(face: &Face, code: u32) -> Result<u16, SystemError> {
    face.cmap.iter().find(|(cp, _)| *cp == code).map(|(_, glyph)| *glyph).ok_or(SystemError::MissingGlyph)
}

/// 文字 `code` (Unicode の符号位置) の送り幅 (画素)。
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの、文字が面の対応に無ければ `MissingGlyph`、32 ビットに収まらなければ `Unsized`
/// - 後: hmtx の送り幅を [`scaled`] で大きさにし、太字は 1 を足した値 (Windows 実機 guest/sysfont.golden の widths・letters) @test(sake::guests sysfont::the_default_host_matches_windows) @test(the_pgothic_advances_follow_hmtx)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, u32) -> Result<i32, SystemError>)]
pub(super) fn advance(files: &[FontFile], face: SystemFace, logical: &Font, code: u32) -> Result<i32, SystemError> {
    let (found, size) = sized(files, face, logical)?;
    let glyph = glyph_of(found, code)?;
    let units = found.advances.get(usize::from(glyph)).or(found.advances.last()).ok_or(SystemError::NoFace)?;
    scaled(u32::from(*units), size, found.upm).and_then(|width| width.checked_add(emboldened(logical))).ok_or(SystemError::Unsized)
}

/// tmHeight (em の画素の数。ダイアログの基準の単位の高さ)。
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの、32 ビットに収まらなければ `Unsized`
/// - 後: em の画素の数 @test(the_pgothic_dialog_font_has_measured_base_units)
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font) -> Result<i32, SystemError>)]
pub(super) fn height(files: &[FontFile], face: SystemFace, logical: &Font) -> Result<i32, SystemError> {
    let (_, size) = sized(files, face, logical)?;
    i32::try_from(size).map_err(|_| SystemError::Unsized)
}

/// GetTextMetricsA の寸法。
///
/// Windows 実機 (guest/sysfont.golden): tmHeight は em の画素の数、tmAscent は usWinAscent を [`scaled`] で、
/// tmDescent は残り、行間は 0、tmAveCharWidth は xAvgCharWidth、tmMaxCharWidth は head の xMax - xMin を [`scaled`] で。
/// 普通の太さの面の太さ 700 は、二つの幅に 1 を足して太さを 700 にする。太さ 0 は面の太さ (guest/outlinetm.ja-golden)。
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの、太さが 0・700・面の usWeightClass と違うか (測っていない)、下線か打ち消し線か、ANSI_CHARSET と SHIFTJIS_CHARSET の他の文字集合か、PANOSE か文字の範囲が測っていない形なら
///   `Unmeasured`、32 ビットに収まらなければ `Unsized`
/// - 後: 上の寸法と、tmCharSet は頼んだ文字集合 @test(sake::guests sysfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, CodePage) -> Result<Metrics, SystemError>)]
pub(super) fn metrics(files: &[FontFile], face: SystemFace, logical: &Font, code_page: CodePage) -> Result<Metrics, SystemError> {
    let (found, size) = sized(files, face, logical)?;
    let weight = if logical.weight() == 0 { u32::from(found.weight) } else { logical.weight() };
    if !(weight == u32::from(found.weight) || (weight == FW_BOLD && found.weight == FW_NORMAL)) || logical.is_decorated() || !matches!(logical.charset(), ANSI_CHARSET | SHIFTJIS_CHARSET) {
        return Err(SystemError::Unmeasured);
    }
    let height = i32::try_from(size).map_err(|_| SystemError::Unsized)?;
    let ascent = scaled(u32::from(found.win_ascent), size, found.upm).ok_or(SystemError::Unsized)?;
    let average = scaled(u32::try_from(found.average_width).map_err(|_| SystemError::Unmeasured)?, size, found.upm).and_then(|width| width.checked_add(emboldened(logical))).ok_or(SystemError::Unsized)?;
    let maximum = scaled(u32::try_from(found.box_width).map_err(|_| SystemError::Unmeasured)?, size, found.upm).and_then(|width| width.checked_add(emboldened(logical))).ok_or(SystemError::Unsized)?;
    Ok(Metrics {
        height,
        ascent,
        descent: height.checked_sub(ascent).ok_or(SystemError::Unsized)?,
        average,
        maximum,
        weight: i32::try_from(weight).map_err(|_| SystemError::Unmeasured)?,
        chars: chars(found.char_range, code_page).ok_or(SystemError::Unmeasured)?,
        pitch_and_family: pitch_and_family(found.panose, found.fixed_pitch, code_page).ok_or(SystemError::Unmeasured)?,
        charset: logical.charset(),
        char_range: found.char_range,
    })
}

/// 名前 `name` (既定の ANSI コードページ `code_page` のバイト、最初の NUL まで) が面の名前 1 の綴り (全ての言語) のどれかと
/// 大文字と小文字まで同じか (GetTextFaceA が選んだ名前をそのまま返す場合)。
///
/// Windows 実機: 英語の名前で選んだ面は英語の名前 (guest/sysfont.golden の face)、日本語の名前で選んだ面は日本語の名前の
/// 932 のバイト (guest/fontw.ja-golden の trial の textface) を返す。
///
/// # 契約
/// - 拒む: 面が無ければ `NoFace`
/// - 後: コードページで読めて、面の綴りのどれかと単位まで同じなら `true`、他は `false` @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests fontw_matches_japanese_windows)
///
/// 篩型で絞らない: 添字や名前はどの値でも (表を引いて比べるだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &[u8], CodePage) -> Result<bool, SystemError>)]
pub(super) fn spelled(files: &[FontFile], face: SystemFace, name: &[u8], code_page: CodePage) -> Result<bool, SystemError> {
    let found = face_of(files, face)?;
    let name = name.split(|&byte| byte == 0).next().unwrap_or_default();
    Ok(wide(name, code_page).is_some_and(|units| found.names.contains(&units)))
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
