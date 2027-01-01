//! フォントの文字集合と名前。

use sake_font::ttf::Reader;
use sake_kernel32_core::codepage::CodePage;

use super::*;
use crate::lettering::{is_stock, system_halt};
use crate::typeface::system;

/// GetTextCharset の、DC でないハンドルの答え (DEFAULT_CHARSET)。
const DEFAULT_CHARSET: u32 = 1;
/// OS/2 の ulUnicodeRange1 から 4 の位置。
const UNICODE_RANGES: [usize; 4] = [42, 46, 50, 54];
/// OS/2 の ulCodePageRange1・2 の位置。
const CODE_PAGE_RANGES: [usize; 2] = [78, 82];

/// OS/2 の表 `os2` の、字の範囲とコードページの印。
///
/// # 契約
/// - 拒む: 版 0 (コードページの印が無い) か、短い表なら `None`
/// - 後: ulUnicodeRange1 から 4 と ulCodePageRange1・2 の順の六つの語 @kani(gdi_font_signature) @test(sake::guests texttable::the_default_host_matches_windows)
#[must_use]
pub fn signature(os2: &Reader<'_>) -> Option<[u32; 6]> {
    if os2.u16(0)? == 0 {
        return None;
    }
    let [first, second, third, fourth] = UNICODE_RANGES;
    let [low, high] = CODE_PAGE_RANGES;
    Some([os2.u32(first)?, os2.u32(second)?, os2.u32(third)?, os2.u32(fourth)?, os2.u32(low)?, os2.u32(high)?])
}

/// `dc` のフォントの文字集合と、その印 (OS/2 の ulUnicodeRange1 から 4 と ulCodePageRange1・2)。
///
/// # 契約
/// - 拒む: 表を引けないフォント、頼んだ文字集合が 0 と 128 の他の登録したフォント、面の文字集合の決まらない機械のフォント、版 0 の OS/2
/// - 後: (文字集合、六つの語)。1252 の SYSTEM_FONT は 0 と 0 の印 @test(sake::guests texttable::the_default_host_matches_windows) @test(sake::guests westfont::the_default_host_matches_windows)
fn charset_facts(lent: &Lettered<'_>, dc: u32) -> Result<(u32, [u32; 6]), Halt> {
    let unmeasured = || refused(Gdi32Case::UnmeasuredFontFacts);
    if is_stock(lent.fonts, dc)? && lent.code_page == CodePage::Western {
        return Ok((0, [0; 6]));
    }
    let found = source(lent.fonts, dc)?;
    let charset = match &found {
        Source::Registered(_, _, logical) => Some(logical.charset()).filter(|charset| matches!(*charset, 0 | system::SHIFTJIS_CHARSET)),
        Source::Machine(_, _, face, logical) => system::charset(logical.charset(), face.code_page),
    };
    let words = found.table(*b"OS/2").and_then(|os2| signature(&os2)).ok_or_else(unmeasured)?;
    Ok((u32::from(charset.ok_or_else(unmeasured)?), words))
}

/// フォントの文字集合を答えて、印を `out` へ書く (NULL なら書かない)。DC でないハンドルは DEFAULT_CHARSET と 0 の印。
fn charset_answered(lent: &mut Lettered<'_>, dc: Hdc, out: Va) -> Result<Answer, Halt> {
    let (charset, words) = if is_no_dc(lent.fonts, dc.0) { (DEFAULT_CHARSET, [0; 6]) } else { charset_facts(lent, dc.0)? };
    if out.get() != 0 {
        let mut bytes = Vec::new();
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        written(&mut lent.guest, out, &bytes)?;
    }
    Ok(Answer::new(charset))
}

/// GetTextCharset: フォントの文字集合。DC でないハンドルは DEFAULT_CHARSET。最後のエラーは変えない。
///
/// # Errors
///
/// 表を引けないフォントと、文字集合の決まらないフォント。
pub fn get_text_charset(mut lent: Lettered<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    charset_answered(&mut lent, dc, Va::new(0))
}

/// GetTextCharsetInfo: フォントの文字集合と、その印 (FONTSIGNATURE)。
///
/// DC でないハンドルは DEFAULT_CHARSET と 0 の印。印は出力先が NULL でなければ書く。旗は見ず、最後のエラーは変えない。
///
/// # Errors
///
/// 表を引けないフォント、文字集合の決まらないフォント、書けない出力先。
pub fn get_text_charset_info(mut lent: Lettered<'_>, (dc, out, _flags): (Hdc, Va, Flags)) -> Result<Answer, Halt> {
    lent.fonts.used(Hgdi(dc.0));
    charset_answered(&mut lent, dc, out)
}

/// 名前 `name` を、置ける単位の数 `room` (出力先が無ければ `None`) に収めて NUL で終える。
///
/// # 契約
/// - 後: `room` より 1 少ない単位までの名前と NUL。`None` なら切らない @kani(gdi_face_name_ended) @test(sake::guests texttable::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<u16>, Option<usize>))]
pub(super) fn end_name(name: &mut Vec<u16>, room: Option<usize>) {
    if let Some(room) = room {
        name.truncate(room.saturating_sub(1));
    }
    name.push(0);
}

/// GetTextFaceW: フォントの名前 (UTF-16)。
///
/// 出力先が NULL でなく大きさが 0 以下なら ERROR_INVALID_PARAMETER で 0、DC でないハンドルは最後のエラーを変えずに 0。出力先が NULL
/// なら NUL も数えた長さ、他は大きさに収まる分と NUL を書いて、書いた長さ (NUL も数える)。
///
/// # Errors
///
/// SYSTEM_FONT の他の表を引けないフォント、名前の読めない面、書けない出力先。
pub fn get_text_face_w(mut lent: Lettered<'_>, (dc, size, out): (Hdc, DataLength, Va)) -> Result<Answer, Halt> {
    if out.get() != 0 && size.0.cast_signed() <= 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    if is_no_dc(lent.fonts, dc.0) {
        return Ok(Answer::new(0));
    }
    let mut name = if is_stock(lent.fonts, dc.0)? {
        "System".encode_utf16().collect()
    } else {
        match source(lent.fonts, dc.0)? {
            Source::Registered(ttf, ..) => ttf.family.iter().copied().take_while(|unit| *unit != 0).collect(),
            Source::Machine(_, _, face, logical) => {
                let bytes = system::text_face(lent.fonts.files(), face, logical).map_err(system_halt)?;
                sake_kernel32_core::codepage::wide(&bytes, face.code_page).ok_or_else(|| refused(Gdi32Case::UnmeasuredSystemFont))?
            }
        }
    };
    end_name(&mut name, (out.get() != 0).then(|| host_len(size.0)));
    if out.get() != 0 {
        let bytes: Vec<u8> = name.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        written(&mut lent.guest, out, &bytes)?;
    }
    count(name.len())
}

