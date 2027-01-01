//! フォントを LOGFONT で答える (GdipGetLogFontA・W)。

use sake_gdiplus_rules::page::logfont_height;
use sake_gdiplus_rules::status::Status;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{GpFont, GpGraphics};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winfiles::path::encode_units;
use crate::cases::GdiplusCase;
use crate::font::typeface::calls::{State, font_for};
use crate::font::typeface::{BOLD, ITALIC, STRIKEOUT, UNDERLINE};
use crate::objects::{answer, held};
use super::{BOLD_WEIGHT, LONGEST_FACE, NORMAL_WEIGHT, Write};

/// 書式 `style` に書式 `bit` があれば 1、無ければ 0。
const fn flag(style: u32, bit: u32) -> u8 {
    if style & bit == 0 { 0 } else { 1 }
}

/// フォント `font` を描く先 `graphics` で描く LOGFONT を、名前を `write` にして `out` へ書く。
fn tell_logfont(mut state: State<'_>, (font, graphics, out): (GpFont, GpGraphics, Va), write: Write) -> Result<Answer, Halt> {
    let font = match font_for(state.fonts, font.0, out)? {
        Ok(font) => font,
        Err(status) => return Ok(answer(status)),
    };
    let graphics = match held(state.graphics, graphics.0)? {
        Ok(graphics) => graphics,
        Err(status) => return Ok(answer(status)),
    };
    let family = match held(state.tables.families, font.family)? {
        Ok(family) => family,
        Err(status) => return Ok(answer(status)),
    };
    if !graphics.converts(font.unit) {
        return Err(Halt::Refused(GdiplusCase::ImageDpi.into()));
    }
    let em = font.length().em(graphics.page.dots());
    let (face, charset) = family.face();
    let Some(face) = write(face, state.tables.code_page) else { return Err(Halt::Refused(GdiplusCase::UnmeasuredFaceName.into())) };
    let weight = if font.style & BOLD == 0 { NORMAL_WEIGHT } else { BOLD_WEIGHT };
    let marks = [flag(font.style, ITALIC), flag(font.style, UNDERLINE), flag(font.style, STRIKEOUT), charset];
    let head = [logfont_height(em), 0, 0, 0, weight, u32::from_le_bytes(marks), 0];
    let mut bytes = Vec::new();
    for word in head {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(face);
    state.guest.write(out, &bytes)?;
    Ok(answer(Status::Ok))
}

/// `GdipGetLogFontA(フォント, 描く先, LOGFONTA の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、書けない名前なら `UnmeasuredFaceName`
/// - 後: フォントか描く先か出力先が NULL なら InvalidParameter。他は高さが em の画素の数の負の数、幅と角度が 0、太さが 400 か 700 の LOGFONT を、
///   名前の NUL まで書いて Ok (その後には触れない) @test(sake_gdiplus_core::font::typeface::logfont::tests::a_logfont_makes_a_font_that_tells_it_back)
pub fn get_log_font_narrow(state: State<'_>, args: (GpFont, GpGraphics, Va)) -> Result<Answer, Halt> {
    tell_logfont(state, args, write_narrow)
}

/// `GdipGetLogFontW(フォント, 描く先, LOGFONTW の出力先)`。
///
/// # 契約
/// - 拒む: [`get_log_font_narrow`] の拒むもの
/// - 後: LOGFONTW についての [`get_log_font_narrow`] の答え @test(sake_gdiplus_core::font::typeface::logfont::tests::a_logfont_makes_a_font_that_tells_it_back)
pub fn get_log_font_wide(state: State<'_>, args: (GpFont, GpGraphics, Va)) -> Result<Answer, Halt> {
    tell_logfont(state, args, write_wide)
}

/// 名前 `face` を LOGFONTW の欄にする。31 単位より長ければ `None`。
fn write_wide(face: &[u16], _code_page: CodePage) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for unit in face {
        bytes.extend(unit.to_le_bytes());
    }
    bytes.extend([0; 2]);
    if face.len() <= LONGEST_FACE { Some(bytes) } else { None }
}

/// 名前 `face` を LOGFONTA の欄にする。コードページに無い字があるか、31 バイトより長ければ `None`。
fn write_narrow(face: &[u16], code_page: CodePage) -> Option<Vec<u8>> {
    let mut bytes = encode_units(face, code_page).ok()?;
    if bytes.len() > LONGEST_FACE {
        return None;
    }
    bytes.push(0);
    Some(bytes)
}
