//! 書体の実体 (IDWriteFontFace) の、書体の表の値だけで答える方法。

use sake_winapi::args::{ComObject, Param};
use sake_winapi::step::{Answer, Halt};

use crate::collections::{Fonts, not_object, number};
use crate::fonts::Word;

pub mod calls;
#[cfg(test)]
mod tests;

/// IDWriteFontFace::GetType。
///
/// # Errors
/// 実体でないポインタ。
///
/// # 契約
/// - 後: 書体の形式 @test(tests::a_face_answers_its_numbers) @test(sake::guests dwface::the_default_host_matches_windows)
pub fn get_type(fonts: Fonts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    fonts.table.face_type(this).map(Answer::new).ok_or_else(not_object)
}

/// IDWriteFontFace::GetIndex。
///
/// # Errors
/// 実体でないポインタ。
///
/// # 契約
/// - 後: ファイルの中の番号 @test(tests::a_face_answers_its_numbers) @test(sake::guests dwface::the_default_host_matches_windows)
pub fn get_index(fonts: Fonts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    number(&fonts, this, Word::Index)
}

/// IDWriteFontFace::GetGlyphCount。
///
/// # Errors
/// 実体でないポインタ。
///
/// # 契約
/// - 後: グリフの数 @test(tests::a_face_answers_its_numbers) @test(sake::guests dwface::the_default_host_matches_windows)
pub fn get_glyph_count(fonts: Fonts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    number(&fonts, this, Word::Glyphs)
}

/// IDWriteFontFace::ReleaseFontTable。
///
/// # Errors
/// 実体でないポインタ。
///
/// # 契約
/// - 後: 何も返さない (渡した表は実体が持ち続ける) @test(tests::a_face_answers_its_numbers) @test(sake::guests dwedge::the_default_host_matches_windows)
pub fn release_font_table(fonts: Fonts<'_>, (this, _context): (ComObject, Param)) -> Result<Answer, Halt> {
    fonts.look(this)?;
    Ok(Answer::new(0))
}
