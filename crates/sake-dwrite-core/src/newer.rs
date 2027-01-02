//! 新しい版のインターフェイス (IDWriteFont1・IDWriteFontFace1・IDWriteFont3・IDWriteFontFace3) の方法。

use sake_font::sysface::FontFile;
use sake_num::Clamped as _;
use sake_winapi::args::{ComObject, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::DwriteCase;
use crate::faces::calls::{Glyphs, broken, file_of};
use crate::fonts::calls::present;
use crate::fonts::Look;
use crate::matching::OBLIQUE;

pub mod calls;
pub mod compatible;
pub mod coverage;
pub mod glyphs;
#[cfg(test)]
pub(crate) mod tests;

/// 斜体の模倣が、高さの 256 分のいくつだけ右へずらすか。
const SLANT: i32 = 87;

/// DWRITE_FONT_METRICS1 の大きさ。
pub const METRICS1: usize = 48;

/// 書体の実体の寸法の元: 表の寸法と、書体の head・OS/2 の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Designed {
    /// DWRITE_FONT_METRICS の 10 語。
    pub design: [u16; 10],
    /// head の箱 (xMin, yMin, xMax, yMax)。
    pub bounds: [i16; 4],
    /// OS/2 の添字の欄: 下付きの横幅・高さ・横ずれ・下へのずれ、上付きの横幅・高さ・横ずれ・上へのずれ。
    pub scripts: [i16; 8],
    /// OS/2 の fsSelection。
    pub selection: u16,
    /// 斜体の模倣があるか。
    pub slanted: bool,
}

/// 斜体の模倣が、高さ `high` (em の単位) の所の横の位置 `across` をずらした位置。
fn slid(across: i16, high: i16, slanted: bool) -> i16 {
    if !slanted {
        return across;
    }
    let shift = i32::from(high).saturating_mul(SLANT) >> 8;
    i16::clamped(i32::from(across).saturating_add(shift))
}

/// DWRITE_FONT_METRICS1 のバイト列。
///
/// # 契約
/// - 後: 10 語の寸法、箱の左・上・右・下、下付きと上付きの位置と大きさ、活字の寸法を持つか (fsSelection の USE_TYPO_METRICS)。斜体の模倣は、高さの 87/256 (切り下げ) だけ箱の左右と添字の横の位置をずらす @test(tests::metrics_without_a_slant_are_the_tables) @test(tests::a_slant_moves_by_the_height) @test(sake::guests dwnewer::the_default_host_matches_windows)
#[must_use]
pub fn metrics1(from: Designed) -> [u8; METRICS1] {
    let [left, bottom, right, top] = from.bounds;
    let [sub_wide, sub_high, sub_across, sub_down, super_wide, super_high, super_across, super_up] = from.scripts;
    let (sub_y, super_y) = (0_i16.saturating_sub(sub_down), super_up);
    let words = [
        slid(left, bottom, from.slanted),
        top,
        slid(right, top, from.slanted),
        bottom,
        slid(sub_across, sub_y, from.slanted),
        sub_y,
        sub_wide,
        sub_high,
        slid(super_across, super_y, from.slanted),
        super_y,
        super_wide,
        super_high,
    ];
    let typographic = u32::from(from.selection & 0x80 != 0);
    let mut bytes = [0; METRICS1];
    let design = from.design.iter().flat_map(|word| word.to_le_bytes());
    let placed = words.iter().flat_map(|word| word.to_le_bytes());
    for (slot, byte) in bytes.iter_mut().zip(design.chain(placed).chain(typographic.to_le_bytes())) {
        *slot = byte;
    }
    bytes
}

/// 書体のファイルの `tag` の表の、`at` から `N` バイト。
fn field<const N: usize>(file: &FontFile, face: usize, tag: [u8; 4], at: usize) -> Result<[u8; N], Halt> {
    let table = file.table(face, tag).ok_or_else(broken)?;
    table.get(at..).and_then(|rest| rest.first_chunk::<N>()).copied().ok_or_else(broken)
}

/// 表の `at` から並ぶ `N` 個の i16。
fn signed<const N: usize>(file: &FontFile, face: usize, tag: [u8; 4], at: usize) -> Result<[i16; N], Halt> {
    let mut words = [0; N];
    for (index, word) in words.iter_mut().enumerate() {
        *word = i16::from_be_bytes(field(file, face, tag, at.saturating_add(index.saturating_mul(2)))?);
    }
    Ok(words)
}

/// 書体 `look` の DWRITE_FONT_METRICS1 の元。
fn designed(files: &[FontFile], look: Look) -> Result<Designed, Halt> {
    let (file, face) = file_of(files, look)?;
    Ok(Designed {
        design: look.row.metrics,
        bounds: signed(file, face, *b"head", 36)?,
        scripts: signed(file, face, *b"OS/2", 10)?,
        selection: u16::from_be_bytes(field(file, face, *b"OS/2", 62)?),
        slanted: look.simulations() & OBLIQUE != 0,
    })
}

/// 書体 `look` の PANOSE の 10 バイト (OS/2 の欄)。
fn panose(files: &[FontFile], look: Look) -> Result<[u8; 10], Halt> {
    let (file, face) = file_of(files, look)?;
    field(file, face, *b"OS/2", 32)
}

/// 書体 `look` が等幅か (post の isFixedPitch)。
fn fixed(files: &[FontFile], look: Look) -> Result<bool, Halt> {
    let (file, face) = file_of(files, look)?;
    Ok(u32::from_be_bytes(field(file, face, *b"post", 12)?) != 0)
}

/// ポインタ `this` の書体か書体の実体。
fn shown(glyphs: &Glyphs<'_>, this: ComObject) -> Result<Look, Halt> {
    glyphs.table.font(this).or_else(|| glyphs.table.face(this)).ok_or_else(|| Halt::Refused(DwriteCase::NotObject.into()))
}
