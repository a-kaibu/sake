//! システムのフォント: 機械のフォントのファイル ([`crate::run::MachineFont`]) の面を名前で選び、輪郭の寸法 (hmtx・OS/2・head) を
//! 大きさに比べて寸法を引く。
//!
//! Windows 実機 (guest/sysfont.golden、msgothic.ttc の MS Gothic・MS PGothic・MS UI Gothic) で測った寸法に従う。
//! 太字・斜体の合成と、測っていない形の面は `SystemError` で断る。

use super::font::Font;
use super::strike::{Dots, StrikeError};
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
    /// 太字か斜体の合成 (測っていない)。
    Styled,
    /// 文字が面の対応 (cmap) に無い。
    MissingGlyph,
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
/// TMPF_TRUETYPE。
///
/// # 契約
/// - 拒む: (2, 11) と等幅の (2, 0) の他は測っていないので `None`
/// - 後: (2, 11) は等幅なら 0x36、そうでなければ 0x27。等幅の (2, 0) は 0x06 @kani(gdi_system_pitch_and_family) @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows)
///
/// 篩型で絞らない: 整数は表を引くだけ
#[flux_rs::spec(fn(Panose, bool) -> Option<u8>)]
pub(in crate::win::gdi32) const fn pitch_and_family(panose: Panose, fixed: bool) -> Option<u8> {
    /// TMPF_FIXED_PITCH (立っていれば可変の幅)。
    const VARIABLE: u8 = 0x01;
    /// TMPF_VECTOR と TMPF_TRUETYPE。
    const OUTLINE: u8 = 0x02 | 0x04;
    /// FF_SWISS。
    const SWISS: u8 = 0x20;
    /// FF_MODERN。
    const MODERN: u8 = 0x30;
    match (panose.family, panose.serif, fixed) {
        (2, 11, true) => Some(MODERN | OUTLINE),
        (2, 11, false) => Some(SWISS | OUTLINE | VARIABLE),
        (2, 0, true) => Some(OUTLINE),
        _ => None,
    }
}

/// tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar: OS/2 の (usFirstCharIndex, usLastCharIndex) から。
///
/// # 契約
/// - 拒む: usFirstCharIndex が 0 でないか usLastCharIndex が 0xFF より小さい面は測っていないので `None`
/// - 後: 0・0xFF・1・2 (Windows 実機 guest/sysfont.golden) @kani(gdi_system_chars) @test(sake::guests sysfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数は比べるだけ
#[flux_rs::spec(fn(CharRange) -> Option<[u8; 4]>)]
pub(super) const fn chars(range: CharRange) -> Option<[u8; 4]> {
    if range.first == 0 && range.last >= 0xFF { Some([0, 0xFF, 1, 2]) } else { None }
}

/// TEXTMETRICW の tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar: OS/2 の (usFirstCharIndex, usLastCharIndex) と頼んだ文字集合から。
///
/// Windows 実機 (guest/fontfilew.ja-golden、SHIFTJIS_CHARSET を頼んだ ＭＳ ゴシック と kz): 最初と最後は OS/2 のまま、
/// 既定の文字は U+FF65、区切りの文字は最初が 0 なら 2、0x20 なら 0x20。
///
/// # 契約
/// - 拒む: SHIFTJIS_CHARSET でない文字集合、最初が 0 と 0x20 でない面は測っていないので `None`
/// - 後: (最初, 最後, 0xFF65, 区切り) @kani(gdi_system_wide_chars) @test(sake::guests fontfilew_matches_japanese_windows)
///
/// 篩型で絞らない: 整数は比べるだけ
#[flux_rs::spec(fn(CharRange, u8) -> Option<[u16; 4]>)]
pub(in crate::win::gdi32) const fn wide_chars(range: CharRange, charset: u8) -> Option<[u16; 4]> {
    if charset != SHIFTJIS_CHARSET {
        return None;
    }
    let brk = match range.first {
        0 => 2,
        0x20 => 0x20,
        _ => return None,
    };
    Some([range.first, range.last, 0xFF65, brk])
}

/// 面と大きさ: 論理フォント `logical` の面と em の画素の数。
///
/// # 契約
/// - 拒む: 面が無い (`NoFace`)、太字か斜体 (`Styled`)、[`ppem`] の拒む高さ (`Unsized`)
/// - 後: (面, em の画素の数) @test(sake::guests sysfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font) -> Result<(&Face, u32), SystemError>)]
fn sized<'a>(files: &'a [FontFile], face: SystemFace, logical: &Font) -> Result<(&'a Face, u32), SystemError> {
    let found = files.get(face.file).and_then(|file| file.faces.get(face.face)).ok_or(SystemError::NoFace)?;
    if logical.is_bold() || logical.is_italic() {
        return Err(SystemError::Styled);
    }
    let size = ppem(logical.effective_height(), found.line_is_em()).ok_or(SystemError::Unsized)?;
    Ok((found, size))
}

/// 文字 `code` (Unicode の符号位置) の送り幅 (画素)。
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの、文字が面の対応に無ければ `MissingGlyph`、32 ビットに収まらなければ `Unsized`、送り幅を字の命令が変える文字 ([`hinted`]) は `Unmeasured`
/// - 後: hmtx の送り幅を [`scaled`] で大きさにした値 (Windows 実機 guest/sysfont.golden の widths・letters、guest/strikes.golden) @test(sake::guests sysfont::the_default_host_matches_windows) @test(the_pgothic_advances_follow_hmtx)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, u32) -> Result<i32, SystemError>)]
pub(super) fn advance(files: &[FontFile], face: SystemFace, logical: &Font, code: u32) -> Result<i32, SystemError> {
    let (found, size) = sized(files, face, logical)?;
    let glyph = glyph_of(found, code).ok_or(SystemError::MissingGlyph)?;
    let units = found.advances.get(usize::from(glyph)).or(found.advances.last()).ok_or(SystemError::NoFace)?;
    if hinted(code, found.fixed_pitch, *units == found.upm, size) {
        return Err(SystemError::Unmeasured);
    }
    scaled(u32::from(*units), size, found.upm).ok_or(SystemError::Unsized)
}

/// 送り幅が hmtx を大きさに比べた値にならないことがある文字か。
///
/// Windows 実機 (CI の windows-2025、msgothic.ttc の 10 から 22 画素): 等幅の面の奇数の大きさでは、漢字やかなの送り幅が半角の幅の
/// 二倍 (11 画素で 12)、ギリシャ文字やキリル文字は大きさのまま (11) に分かれる。可変の幅の面では、半角のカナのいくつかが 1 画素広い。
///
/// # 契約
/// - 後: ASCII は偽。等幅の面は、全角 (送り幅が em) で大きさが奇数なら真。可変の幅の面は、半角のカナ (U+FF61 から U+FF9F) なら真 @kani(gdi_system_hinted) @test(sake::guests strikes::the_default_host_matches_windows)
///
/// 篩型で絞らない: 符号位置と大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, bool, bool, u32) -> bool)]
pub(super) const fn hinted(code: u32, fixed: bool, full: bool, ppem: u32) -> bool {
    if code < 0x80 {
        false
    } else if fixed {
        full && ppem & 1 == 1
    } else {
        code >= 0xFF61 && code <= 0xFF9F
    }
}

/// 埋め込みビットマップで一行を並べられない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineError {
    /// 面の寸法を引けない。
    System(SystemError),
    /// 像を引けない。
    Strike(StrikeError),
}

/// 埋め込みビットマップで並べた一行の文字。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// 行の幅 (送り幅の和)。
    pub width: i32,
    /// 行の高さ (tmHeight)。
    pub height: i32,
    /// 行の上端から基準の線まで (tmAscent)。
    pub ascent: i32,
    /// 文字ごとの (行の左端からのペンの位置, 像)。
    pub glyphs: Vec<(i32, Dots)>,
}

/// 文字の並び `codes` (Unicode の符号位置) を、面の埋め込みビットマップで一行に並べる。
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの、文字が面の対応に無ければ `MissingGlyph`、下線か打ち消し線なら `Unmeasured`、その大きさの像か文字の像を引けなければ `Strike`、32 ビットに収まらなければ `Unsized`
/// - 後: ペンは文字ごとに [`advance`] だけ進み、tmAscent は usWinAscent を [`scaled`] にした値 (Windows 実機 guest/strikes.golden) @test(sake::guests strikes::the_default_host_matches_windows)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font, &[u32]) -> Result<Line, LineError>)]
pub(super) fn strike_line(files: &[FontFile], face: SystemFace, logical: &Font, codes: &[u32]) -> Result<Line, LineError> {
    let (found, size) = sized(files, face, logical).map_err(LineError::System)?;
    if logical.is_decorated() {
        return Err(LineError::System(SystemError::Unmeasured));
    }
    let strikes = files.get(face.file).zip(found.strikes).and_then(|(file, index)| file.strikes.get(index)).ok_or(LineError::Strike(StrikeError::NoStrike))?;
    if !strikes.has(size) {
        return Err(LineError::Strike(StrikeError::NoStrike));
    }
    let mut width = 0i32;
    let mut glyphs = Vec::with_capacity(codes.len());
    for &code in codes {
        let glyph = glyph_of(found, code).ok_or(LineError::System(SystemError::MissingGlyph))?;
        glyphs.push((width, strikes.dots(size, glyph).map_err(LineError::Strike)?));
        width = width.checked_add(advance(files, face, logical, code).map_err(LineError::System)?).ok_or(LineError::System(SystemError::Unsized))?;
    }
    let height = i32::try_from(size).map_err(|_| LineError::System(SystemError::Unsized))?;
    let ascent = scaled(u32::from(found.win_ascent), size, found.upm).ok_or(LineError::System(SystemError::Unsized))?;
    Ok(Line { width, height, ascent, glyphs })
}

/// 面 `face` の文字 `code` のグリフの番号 (対応の並びは符号位置の順なので、半分ずつ狭めて探す)。
///
/// # 契約
/// - 拒む: 文字が面の対応に無ければ `None`
/// - 後: 対応の並びのその文字のグリフ @test(the_binary_search_finds_what_a_scan_finds)
///
/// 篩型で絞らない: 符号位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Face, u32) -> Option<u16>)]
fn glyph_of(face: &Face, code: u32) -> Option<u16> {
    let at = face.cmap.partition_point(|(have, _)| *have < code);
    face.cmap.get(at).filter(|(have, _)| *have == code).map(|(_, glyph)| *glyph)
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
///
/// # 契約
/// - 拒む: [`sized`] の拒むもの、太さが面の usWeightClass と違うか (測っていない)、下線か打ち消し線か、ANSI_CHARSET と SHIFTJIS_CHARSET の他の文字集合か、PANOSE か文字の範囲が測っていない形なら
///   `Unmeasured`、32 ビットに収まらなければ `Unsized`
/// - 後: 上の寸法と、tmCharSet は頼んだ文字集合 @test(sake::guests sysfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 添字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[FontFile], SystemFace, &Font) -> Result<Metrics, SystemError>)]
pub(super) fn metrics(files: &[FontFile], face: SystemFace, logical: &Font) -> Result<Metrics, SystemError> {
    let (found, size) = sized(files, face, logical)?;
    if logical.weight() != u32::from(found.weight) || logical.is_decorated() || !matches!(logical.charset(), ANSI_CHARSET | SHIFTJIS_CHARSET) {
        return Err(SystemError::Unmeasured);
    }
    let height = i32::try_from(size).map_err(|_| SystemError::Unsized)?;
    let ascent = scaled(u32::from(found.win_ascent), size, found.upm).ok_or(SystemError::Unsized)?;
    let average = scaled(u32::try_from(found.average_width).map_err(|_| SystemError::Unmeasured)?, size, found.upm).ok_or(SystemError::Unsized)?;
    let maximum = scaled(u32::try_from(found.box_width).map_err(|_| SystemError::Unmeasured)?, size, found.upm).ok_or(SystemError::Unsized)?;
    Ok(Metrics {
        height,
        ascent,
        descent: height.checked_sub(ascent).ok_or(SystemError::Unsized)?,
        average,
        maximum,
        weight: i32::from(found.weight),
        chars: chars(found.char_range).ok_or(SystemError::Unmeasured)?,
        pitch_and_family: pitch_and_family(found.panose, found.fixed_pitch).ok_or(SystemError::Unmeasured)?,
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
    let found = files.get(face.file).and_then(|file| file.faces.get(face.face)).ok_or(SystemError::NoFace)?;
    let name = name.split(|&byte| byte == 0).next().unwrap_or_default();
    Ok(wide(name, code_page).is_some_and(|units| found.names.contains(&units)))
}

#[cfg(test)]
pub(super) mod tests;

#[cfg(kani)]
mod proofs;
