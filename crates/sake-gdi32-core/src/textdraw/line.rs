//! 文字列を、DC に選んだフォントの字で並べる。

use sake_font::sysface::FontFile;
use sake_winapi::step::Halt;

use super::shape::{Laid, Pace, arranged, memory_line, raster_line};
use super::{Smoothing, Text, Writer};
use crate::cases::Gdi32Case;
use crate::fonted;
use crate::lettering::{refused, system_halt, translated};
use crate::logfont::Font;
use crate::ruler::system_codes;
use crate::surface::Depth;
use crate::textout::{self, UnitRefusal};
use crate::typeface::system::{self, SystemFace};
use sake_font::ttf::Ttf;

/// メモリのフォントで描く文字列のグリフの番号。
///
/// # 契約
/// - 拒む: A の関数の ASCII (0x20 から 0x7E) でないバイトは `NonAsciiChar`、W の関数の面に無い文字は Windows がつないだ別のフォントから描くので `LinkedFontGlyph`
/// - 後: 文字ごとの番号。面に無い ASCII の文字と、番号で渡した面に無い番号は 0 @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests textoutw::the_default_host_matches_windows)
fn memory_glyphs(font: &Ttf, text: &Text) -> Result<Vec<u16>, Halt> {
    match text {
        Text::Ansi(bytes) => {
            let codes = textout::ascii_codes(bytes).ok_or_else(|| refused(Gdi32Case::NonAsciiChar))?;
            Ok(codes.into_iter().map(|code| sake_font::ttf::glyph_of(font, code)).collect())
        }
        Text::Wide(units) => {
            let found = |unit: &u16| font.cmap.iter().find(|(code, _)| *code == u32::from(*unit)).map(|(_, glyph)| *glyph);
            units.iter().map(found).collect::<Option<Vec<u16>>>().ok_or_else(|| refused(Gdi32Case::LinkedFontGlyph))
        }
        Text::Glyphs(glyphs) => Ok(glyphs.iter().map(|&glyph| if glyph < font.num_glyphs { glyph } else { 0 }).collect()),
    }
}

/// 機械のフォントで描く文字列の文字。
///
/// # 契約
/// - 拒む: A の関数の [`system_codes`] の拒むバイト、W の関数の制御文字 (0x00-0x1F・0x7F) は `ControlCharacter`、サロゲートは `UnmeasuredCharacter`
/// - 後: 文字ごとの符号位置か番号 @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textoutg::the_default_host_matches_windows)
fn system_letters(files: &[FontFile], face: SystemFace, logical: &Font, text: &Text) -> Result<Vec<system::Letter>, Halt> {
    match text {
        Text::Ansi(bytes) => Ok(system_codes(files, face, logical, bytes)?.into_iter().map(system::Letter::Code).collect()),
        Text::Wide(units) => {
            let mut letters = Vec::with_capacity(units.len());
            for &unit in units {
                let code = textout::unit_code(unit).map_err(|refusal| match refusal {
                    UnitRefusal::Control => refused(Gdi32Case::ControlCharacter),
                    UnitRefusal::Surrogate => refused(Gdi32Case::UnmeasuredCharacter),
                })?;
                letters.push(system::Letter::Code(code));
            }
            Ok(letters)
        }
        Text::Glyphs(glyphs) => Ok(glyphs.iter().copied().map(system::Letter::Glyph).collect()),
    }
}

/// 文字列 `text` を、`depth` の画素の面へ、選んだフォントで並べる。
///
/// # 契約
/// - 拒む: メモリのフォントでも機械のフォントでもないフォントは `DrawNonMemoryFont`、[`memory_glyphs`]・[`system_letters`]・[`memory_line`]・[`system::line`] の拒むもの、和の溢れ
/// - 後: 選んだフォントの並び @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests japan::widefont::the_japanese_host_matches_windows) @test(sake::guests textoutg::the_default_host_matches_windows)
pub(super) fn laid(fonts: &dyn Writer, dc: u32, text: &Text, (extra, pace): (i32, &Pace), depth: Depth, smoothing: Smoothing) -> Result<Laid, Halt> {
    translated(fonts, dc)?;
    if let Some((ttf, logical)) = fonted::memfont(fonts, dc) {
        return memory_line(ttf, logical, &memory_glyphs(ttf, text)?, i64::from(extra), pace, smoothing);
    }
    if let (Some(font), Text::Ansi(bytes)) = (fonted::raster(fonts, dc), text) {
        return raster_line(fonts.files(), font, bytes, i64::from(extra), pace);
    }
    let (face, logical) = fonted::system_face(fonts, dc).ok_or_else(|| refused(Gdi32Case::DrawNonMemoryFont))?;
    let letters = system_letters(fonts.files(), face, logical, text)?;
    let line = system::line(fonts.files(), face, logical, &letters, depth == Depth::Indexed8).map_err(system_halt)?;
    arranged(&line, i64::from(extra), pace).ok_or_else(|| refused(Gdi32Case::TooWide))
}
