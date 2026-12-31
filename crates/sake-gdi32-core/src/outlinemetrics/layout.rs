//! OUTLINETEXTMETRICA と OUTLINETEXTMETRICW のバイトの並び。

use sake_font::sysface::{Face, FontFile, OutlineUnits};
use sake_kernel32_core::codepage::{self, CodePage};

use super::{FIXED_LEN, WIDE_FIXED_LEN};
use crate::logfont::Font;
use crate::runs::{Len, wide_string_bytes};
use crate::scaling::Em;
use crate::textmetrics::system_longs;
use crate::typeface::system::{self, SystemError, SystemFace};
use crate::typeface::wire;

/// OS/2 の fsSelection の BOLD。
const SELECTION_BOLD: u16 = 0x20;
/// OS/2 の fsSelection の REGULAR。
const SELECTION_REGULAR: u16 = 0x40;
/// 文字列の並び: 名前の番号 1 (ファミリ)・4 (全体)・2 (形)・3 (識別)。
const NAME_ORDER: [u16; 4] = [1, 4, 2, 3];

/// 既定のコードページの言語 (名前表の言語)。
///
/// # 契約
/// - 後: 932 は日本語 0x411、1252 は英語 0x409 @kani(gdi_outline_language)
pub(super) const fn language(code_page: CodePage) -> u16 {
    match code_page {
        CodePage::Japanese => 0x411,
        CodePage::Western => 0x409,
    }
}

/// 面の文字列。
struct Strings {
    /// [`NAME_ORDER`] の順の、NUL で終わる ANSI のバイト。
    ansi: Vec<Vec<u8>>,
    /// OUTLINETEXTMETRICW の全体の大きさ (NUL で終わる UTF-16 の文字列まで)。
    wide_total: usize,
}

/// 面の名前表の、既定のコードページの言語の名前 `id` の UTF-16 の単位。
///
/// # 契約
/// - 拒む: その名前が無ければ `Unmeasured`
/// - 後: 名前表の順で初めの綴り @test(sake::guests japan::outlinetm::the_japanese_host_matches_windows) @test(sake::guests japan::widefont::the_japanese_host_matches_windows)
fn named(face: &Face, id: u16, code_page: CodePage) -> Result<&[u16], SystemError> {
    let found = face.spellings.iter().find(|spelling| spelling.id == id && spelling.language == language(code_page));
    Ok(&found.ok_or(SystemError::Unmeasured)?.units)
}

/// 面の 4 つの文字列 ([`NAME_ORDER`] の順)。
///
/// # 契約
/// - 拒む: 既定のコードページの言語の名前が無いか、ANSI にできなければ `Unmeasured`、大きさが収まらなければ `Unsized`
/// - 後: 4 つの NUL で終わるバイトの列と、UTF-16 で並べた構造体の大きさ @test(sake::guests japan::outlinetm::the_japanese_host_matches_windows)
fn strings(face: &Face, code_page: CodePage) -> Result<Strings, SystemError> {
    let mut found = Strings { ansi: Vec::new(), wide_total: WIDE_FIXED_LEN };
    for id in NAME_ORDER {
        let units = named(face, id, code_page)?;
        let mut bytes = codepage::ansi(units, code_page).ok_or(SystemError::Unmeasured)?;
        bytes.push(0);
        found.ansi.push(bytes);
        let wide = wide_string_bytes(units.len()).ok_or(SystemError::Unsized)?;
        found.wide_total = Len(found.wide_total).plus(wide).ok_or(SystemError::Unsized)?.0;
    }
    Ok(found)
}

/// 機械のフォントの OUTLINETEXTMETRIC。
pub(super) struct Outline {
    /// OUTLINETEXTMETRICA の全体 (文字列まで)。
    pub(super) ansi: Vec<u8>,
    /// その大きさ。
    pub(super) total: u32,
    /// OUTLINETEXTMETRICW の全体の大きさ。
    pub(super) wide_total: u32,
}

/// 構造体の後ろの寸法の欄 (otmMacAscent の前の fsSelection から otmsUnderscorePosition まで)。
///
/// # 契約
/// - 拒む: 傾いた面と、太さの印が REGULAR でない面は `Unmeasured`、32 ビットに収まらなければ `Unsized`
/// - 後: 124 バイトの DWORD の並び @test(sake::guests japan::outlinetm::the_japanese_host_matches_windows)
fn dimensions(face: &Face, ppem: u32, bold: bool) -> Result<Vec<u8>, SystemError> {
    let OutlineUnits { panose: _, embedding, selection, slope, italic_angle, typo, bounds, mac, lowest_ppem, subscript, superscript, strikeout, underline } = face.outline;
    if selection != SELECTION_REGULAR || italic_angle != 0 {
        return Err(SystemError::Unmeasured);
    }
    let em = Em { ppem, upm: face.upm };
    let px = |units: i16| em.signed(i32::from(units)).ok_or(SystemError::Unsized);
    let em_part = |divisor: u16| em.portion(divisor).ok_or(SystemError::Unsized);
    let [left, bottom, right, top] = bounds;
    let mut words = vec![
        i32::from(if bold { SELECTION_BOLD } else { selection }),
        i32::from(embedding),
        i32::from(slope[0]),
        i32::from(slope[1]),
        0,
        i32::from(face.upm),
        px(typo[0])?,
        px(typo[1])?,
        px(typo[2])?,
        em_part(2)?,
        em_part(4)?,
        px(left)?,
        px(top)?,
        px(right)?,
        px(bottom)?,
        px(mac[0])?,
        px(mac[1])?,
        px(mac[2])?,
        i32::from(lowest_ppem),
    ];
    for units in subscript.into_iter().chain(superscript).chain(strikeout) {
        words.push(px(units)?);
    }
    words.push(px(underline[1])?);
    words.push(px(underline[0])?);
    Ok(words.into_iter().flat_map(i32::to_le_bytes).collect())
}

/// 機械のフォントの OUTLINETEXTMETRICA の全体 (文字列まで。詰め物は 0)。
///
/// # 契約
/// - 拒む: [`system::metrics`] と [`system::chars`] の拒むもの、[`dimensions`] と [`strings`] の拒むもの
/// - 後: otmSize は全体の大きさ、寸法は大きさの画素、文字列は 212 バイトの後ろ、広い形の大きさ @test(sake::guests japan::outlinetm::the_japanese_host_matches_windows)
pub(super) fn whole(files: &[FontFile], face: SystemFace, logical: &Font, code_page: CodePage) -> Result<Outline, SystemError> {
    let metrics = system::metrics(files, face, logical)?;
    let system::Sized { file: _, face: found, code_page: _, size, bold, shell } = system::sized(files, face, logical)?;
    if shell.is_some() {
        // 寸法が Tahoma のもので、面のファイルから作れない。測っていない。
        return Err(SystemError::Unmeasured);
    }
    let ppem = size.square().ok_or(SystemError::Unmeasured)?;
    let strings = strings(found, code_page)?;
    let [first, last, default, brk] = metrics.chars.ansi(code_page).ok_or(SystemError::Unmeasured)?;
    let mut bytes = vec![0; 4];
    bytes.extend(wire::textmetrica_bytes(wire::longs(system_longs(&metrics)).ok_or(SystemError::Unmeasured)?, [first, last, default, brk, 0, 0, 0, metrics.pitch_and_family, metrics.charset]));
    // tmCharSet の後ろの詰め物の 3 バイトと otmFiller。
    bytes.extend([0; 4]);
    bytes.extend(found.outline.panose);
    // PANOSE の後ろの詰め物。
    bytes.push(0);
    bytes.extend(dimensions(found, ppem, bold)?);
    let size = |len: usize| sake_num::len32(len).ok_or(SystemError::Unsized);
    let mut at = FIXED_LEN;
    for text in &strings.ansi {
        bytes.extend(size(at)?.to_le_bytes());
        at = Len(at).plus(text.len()).ok_or(SystemError::Unsized)?.0;
    }
    bytes.extend(strings.ansi.into_iter().flatten());
    Ok(Outline { ansi: sized_bytes(bytes, size(at)?), total: size(at)?, wide_total: size(strings.wide_total)? })
}

/// OUTLINETEXTMETRICW の全体: 大きさ、TEXTMETRICW の 60 バイト `text`、PANOSE、寸法、文字列の位置、文字列。
///
/// # 契約
/// - 拒む: [`dimensions`] と [`named`] の拒むもの、大きさが収まらなければ `Unsized`
/// - 後: 固定の 216 バイトと、NUL で終わる [`NAME_ORDER`] の順の四つの名前。名前の欄は構造の頭からの位置、頭の語は全体の大きさ @test(sake::guests japan::widefont::the_japanese_host_matches_windows)
pub(super) fn wide_whole(face: &Face, ppem: u32, bold: bool, text: &[u8], code_page: CodePage) -> Result<Vec<u8>, SystemError> {
    let size = |len: usize| sake_num::len32(len).ok_or(SystemError::Unsized);
    let mut names = Vec::new();
    let mut offsets = Vec::new();
    for id in NAME_ORDER {
        offsets.extend(size(names.len().checked_add(WIDE_FIXED_LEN).ok_or(SystemError::Unsized)?)?.to_le_bytes());
        names.extend(named(face, id, code_page)?.iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes()));
    }
    let mut bytes = vec![0; 4];
    bytes.extend_from_slice(text);
    // 詰め物の 1 バイト (otmFiller)、PANOSE の 10 バイト、語の境までの 1 バイト。
    bytes.push(0);
    bytes.extend(face.outline.panose);
    bytes.push(0);
    bytes.extend(dimensions(face, ppem, bold)?);
    bytes.extend(offsets);
    bytes.extend(names);
    let whole = size(bytes.len())?;
    Ok(sized_bytes(bytes, whole))
}

/// 初めの DWORD (otmSize) を `size` にする。
pub(super) fn sized_bytes(mut bytes: Vec<u8>, size: u32) -> Vec<u8> {
    for (slot, byte) in bytes.iter_mut().zip(size.to_le_bytes()) {
        *slot = byte;
    }
    bytes
}
