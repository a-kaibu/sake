//! 機械のフォントの字の形と進み。

use sake_font::sysface::FontFile;

use crate::glyphform::{Form, LineBox, Shade, Smoothing, form, is_gray_measured, is_measured};
use crate::logfont::Font;
use crate::scaling::Rows;
use crate::typeface::system::{self, Stepping, SystemError, SystemFace};

use super::Code;

/// ANTIALIASED_QUALITY。
pub const ANTIALIASED_QUALITY: u8 = 4;

/// 面がその大きさに持つ滑らかさの手段。
///
/// # 契約
/// - 後: gasp が灰色にすれば [`Smoothing::Gray`]、他は埋め込みのビットマップがあれば [`Smoothing::Strike`] @test(a_face_is_grayed_only_at_measured_sizes) @test(sake::guests glyphindex::the_default_host_matches_windows)
#[must_use]
pub fn smoothing(found: &system::Sized<'_>) -> Smoothing {
    match found.size.square() {
        Some(ppem) if found.face.grays(ppem) == Some(true) => Smoothing::Gray,
        Some(ppem) if found.face.has_strike(ppem) => Smoothing::Strike,
        _ => Smoothing::Plain,
    }
}

/// グリフ `glyph` を灰色の滑らかさの命令で描いた形 (輪郭の無い字は `None`) と、命令の送り幅。
///
/// # 契約
/// - 拒む: 確かめていない大きさか太字 ([`is_gray_measured`]) は `Unmeasured`、命令を実行できないか走査変換できなければ `Undrawable`
/// - 後: 行の箱 `lines` で切った形と送り幅 @test(a_face_is_grayed_only_at_measured_sizes) @test(sake::guests glyphindex::the_default_host_matches_windows)
pub fn grayed(found: &system::Sized<'_>, glyph: u16, shade: Shade, lines: LineBox) -> Result<(Option<Form>, i32), SystemError> {
    if !is_gray_measured(found.size, found.bold, smoothing(found)) {
        return Err(SystemError::Unmeasured);
    }
    let hinted = found.file.gray_hinted(found.face, glyph, found.size).ok_or(SystemError::Undrawable)?;
    if hinted.contours.iter().all(Vec::is_empty) {
        return Ok((None, hinted.advance));
    }
    Ok((Some(form(&hinted, shade, false, lines).ok_or(SystemError::Undrawable)?), hinted.advance))
}

/// 機械のフォントの字の形と進み。
///
/// ANTIALIASED_QUALITY の濃さの形は灰色の滑らかさの命令 ([`grayed`])、他は白黒の描画の命令で描く。
///
/// # 契約
/// - 拒む: [`system::metrics`] の拒むもの、下線か打ち消し線、測っていない大きさは `Unmeasured`、灰色で描かないグリフの番号は `Unmeasured`、[`system::draws_own_glyph`] でない文字は `Linked`、面に無い文字は `MissingGlyph`、
///   読めないか走査変換できない輪郭は `Undrawable`
/// - 後: 形 (輪郭の無い字は `None`) と進み @test(sake::guests glyphhash::the_default_host_matches_windows) @test(sake::guests glyphforms::the_default_host_matches_windows) @test(sake::guests glyphbits::the_default_host_matches_windows) @test(a_face_is_grayed_only_at_measured_sizes) @test(sake::guests glyphindex::the_default_host_matches_windows)
pub(super) fn drawn(files: &[FontFile], face: SystemFace, logical: &Font, code: Code, shade: Shade) -> Result<(Option<Form>, i32), SystemError> {
    let metrics = system::metrics(files, face, logical)?;
    let found = system::sized(files, face, logical)?;
    if system::styles::unpainted(found.face) {
        return Err(SystemError::Unmeasured);
    }
    let lines = LineBox::from(Rows { ascent: metrics.ascent, descent: metrics.descent });
    let gray = logical.quality() == ANTIALIASED_QUALITY && shade != Shade::Bit;
    if !gray && !is_measured(shade, found.size) {
        return Err(SystemError::Unmeasured);
    }
    let (glyph, spaced) = match code {
        Code::Letter(code) => {
            let placed = match found.placed(code) {
                Err(SystemError::MissingGlyph) if system::is_undefined(code) => found.undefined()?,
                placed => placed?,
            };
            if !system::draws_own_glyph(found.face, code, face.code_page) {
                return Err(SystemError::Linked);
            }
            placed
        }
        Code::Index(glyph) if gray => (glyph, found.stepped(glyph, None)?),
        Code::Index(_) => return Err(SystemError::Unmeasured),
    };
    if gray {
        let (form, outline) = grayed(&found, glyph, shade, lines)?;
        return Ok((form, found.outlined(glyph, Stepping { outline, spaced })?));
    }
    let hinted = found.file.hinted(found.face, glyph, found.size).ok_or(SystemError::Undrawable)?;
    let advance = found.outlined(glyph, Stepping { outline: hinted.advance, spaced })?;
    if hinted.contours.iter().all(Vec::is_empty) {
        return Ok((None, advance));
    }
    Ok((Some(form(&hinted, shade, found.bold, lines).ok_or(SystemError::Undrawable)?), advance))
}
