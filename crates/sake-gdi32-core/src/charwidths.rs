//! 文字の幅と、字の前後の隙間を分けた幅 (ABC) の関数: 文字の範囲の A と W、グリフの番号の I。
//!
//! 規則は CI の Windows で、メモリのフォントと MS ゴシックの三つの面を測った (guest/textwide.golden、docs/measured/gdi32.md)。

use sake_winapi::args::{DataLength, Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};

use crate::advances::{Codes, Reading, Shape, glyph_list_bytes, numbered};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::fonted::{fonted, smooth_of};
use crate::lettering::{Lettered, Lettering, is_no_dc, refused, written};
use crate::smooth::{Smooth, Unsmooth};

#[cfg(test)]
mod tests;

/// DC `dc` のフォントで `shape` の値を測るときの、字の作り方。
///
/// 送り幅は字の作り方で変わらないので、[`Unsmooth::Unsettled`] でも断らない。
fn smooth_for(fonts: &dyn Lettering, dc: u32, shape: Shape) -> Result<Smooth, Halt> {
    match (smooth_of(fonts, dc), shape) {
        (Ok(smooth), _) => Ok(smooth),
        (Err(Unsmooth::Unsettled), Shape::Whole | Shape::Sixteenth) => Ok(Smooth::Bilevel),
        (Err(Unsmooth::Unsettled), Shape::Sides | Shape::FloatSides) => Err(refused(Gdi32Case::UnsettledSmoothing)),
        (Err(Unsmooth::Unmeasured), _) => Err(refused(Gdi32Case::UnmeasuredWideFont)),
    }
}

/// 一つの字の `values` を、関数の書く形のバイトにして `bytes` の後ろへ足す ([`Shape::append`])。
fn append(values: [i32; 3], shape: Shape, bytes: &mut Vec<u8>) -> Result<(), Halt> {
    shape.append(values, bytes).map_err(refused)
}

/// 出力先に `bytes` を書いて TRUE。
fn written_true(lent: &mut Lettered<'_>, out: Va, bytes: &[u8]) -> Result<Answer, Halt> {
    written(&mut lent.guest, out, bytes)?;
    Ok(Answer::new(1))
}

/// 文字の範囲の値を書く関数の答え。DC でないハンドルは [`Codes::no_dc_error`] で FALSE、[`Codes::in_bytes`] か [`Codes::in_units`] の
/// 受け取らない範囲は ERROR_INVALID_PARAMETER で FALSE、他は両端を含む範囲の値を書いて TRUE (最後のエラーは変えない)。
fn ranged(mut lent: Lettered<'_>, (dc, first, last, out): (u32, u32, u32, Va), reading: Reading, shape: Shape) -> Result<Answer, Halt> {
    let codes = Codes { first, last };
    if is_no_dc(lent.fonts, dc) {
        return Ok(Answer::fail(codes.no_dc_error(reading, shape), 0));
    }
    let font = fonted(lent.fonts, dc)?;
    let taken = match reading {
        Reading::Bytes => codes.in_bytes(font.doubles()),
        Reading::Units => codes.in_units(shape),
    };
    if !taken {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let smooth = smooth_for(lent.fonts, dc, shape)?;
    let mut bytes = Vec::new();
    for code in first..=last {
        append(font.char_values(code, reading, (shape, smooth), lent.code_page)?, shape, &mut bytes)?;
    }
    lent.fonts.used(Hgdi(dc));
    written_true(&mut lent, out, &bytes)
}

/// グリフの番号の並びの値を書く関数の答え。`list` が NULL なら `first` から `count` 個の番号、他は `list` の番号の並び。
///
/// 0 個は何も書かずに、送り幅の関数は TRUE、ABC の関数は FALSE (最後のエラーは変えない。DC でないハンドルでも同じ)。
/// DC でないハンドルは ERROR_INVALID_HANDLE で FALSE。
fn listed(mut lent: Lettered<'_>, (dc, first, count): (u32, u32, u32), (list, out): (Va, Va), shape: Shape) -> Result<Answer, Halt> {
    if count == 0 {
        return Ok(Answer::new(shape.none_listed()));
    }
    if is_no_dc(lent.fonts, dc) {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    let wide = || refused(Gdi32Case::TooWide);
    let mut glyphs = Vec::new();
    if list.get() == 0 {
        for at in 0..count {
            glyphs.push(numbered(Codes { first, last: at }).ok_or_else(wide)?);
        }
    } else {
        let len = glyph_list_bytes(count).ok_or_else(wide)?;
        let read = lent.guest.read_vec(list, len).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnreadableString))?;
        for pair in read.as_chunks::<2>().0 {
            glyphs.push(u16::from_le_bytes(*pair));
        }
    }
    let font = fonted(lent.fonts, dc)?;
    let smooth = smooth_for(lent.fonts, dc, shape)?;
    let mut bytes = Vec::new();
    for glyph in glyphs {
        append(font.glyph_values(glyph, (shape, smooth))?, shape, &mut bytes)?;
    }
    if matches!(shape, Shape::Sides) {
        lent.fonts.used(Hgdi(dc));
    }
    written_true(&mut lent, out, &bytes)
}

/// GetCharWidthA と GetCharWidth32A: バイトの字の範囲の送り幅 (INT)。
///
/// # Errors
///
/// 答えられないフォントと字、書けない出力先。
pub fn get_char_width_a(lent: Lettered<'_>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Answer, Halt> {
    ranged(lent, (dc.0, first.0, last.0, out), Reading::Bytes, Shape::Whole)
}

/// GetCharWidthW と GetCharWidth32W: UTF-16 の単位の範囲の送り幅 (INT)。
///
/// # Errors
///
/// 答えられないフォントと字、書けない出力先。
pub fn get_char_width_w(lent: Lettered<'_>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Answer, Halt> {
    ranged(lent, (dc.0, first.0, last.0, out), Reading::Units, Shape::Whole)
}

/// GetCharWidthFloatA: バイトの字の範囲の送り幅の 16 分の 1 (FLOAT)。
///
/// # Errors
///
/// 答えられないフォントと字、書けない出力先。
pub fn get_char_width_float_a(lent: Lettered<'_>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Answer, Halt> {
    ranged(lent, (dc.0, first.0, last.0, out), Reading::Bytes, Shape::Sixteenth)
}

/// GetCharWidthFloatW: UTF-16 の単位の範囲の送り幅の 16 分の 1 (FLOAT)。
///
/// # Errors
///
/// 答えられないフォントと字、書けない出力先。
pub fn get_char_width_float_w(lent: Lettered<'_>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Answer, Halt> {
    ranged(lent, (dc.0, first.0, last.0, out), Reading::Units, Shape::Sixteenth)
}

/// GetCharABCWidthsA: バイトの字の範囲の三つの幅 (INT)。
///
/// # Errors
///
/// 答えられないフォントと字、書けない出力先。
pub fn get_char_abc_widths_a(lent: Lettered<'_>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Answer, Halt> {
    ranged(lent, (dc.0, first.0, last.0, out), Reading::Bytes, Shape::Sides)
}

/// GetCharABCWidthsW: UTF-16 の単位の範囲の三つの幅 (INT)。
///
/// # Errors
///
/// 答えられないフォントと字、書けない出力先。
pub fn get_char_abc_widths_w(lent: Lettered<'_>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Answer, Halt> {
    ranged(lent, (dc.0, first.0, last.0, out), Reading::Units, Shape::Sides)
}

/// GetCharABCWidthsFloatA: バイトの字の範囲の三つの幅 (FLOAT)。
///
/// # Errors
///
/// 答えられないフォントと字、書けない出力先。
pub fn get_char_abc_widths_float_a(lent: Lettered<'_>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Answer, Halt> {
    ranged(lent, (dc.0, first.0, last.0, out), Reading::Bytes, Shape::FloatSides)
}

/// GetCharABCWidthsFloatW: UTF-16 の単位の範囲の三つの幅 (FLOAT)。
///
/// # Errors
///
/// 答えられないフォントと字、書けない出力先。
pub fn get_char_abc_widths_float_w(lent: Lettered<'_>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Answer, Halt> {
    ranged(lent, (dc.0, first.0, last.0, out), Reading::Units, Shape::FloatSides)
}

/// GetCharWidthI: グリフの番号の並びの送り幅 (INT)。
///
/// # Errors
///
/// 答えられないフォントとグリフ、読めない並び、書けない出力先。
pub fn get_char_width_i(lent: Lettered<'_>, (dc, first, count, list, out): (Hdc, Number, DataLength, Va, Va)) -> Result<Answer, Halt> {
    listed(lent, (dc.0, first.0, count.0), (list, out), Shape::Whole)
}

/// GetCharABCWidthsI: グリフの番号の並びの三つの幅 (INT)。
///
/// # Errors
///
/// 答えられないフォントとグリフ、読めない並び、書けない出力先。
pub fn get_char_abc_widths_i(lent: Lettered<'_>, (dc, first, count, list, out): (Hdc, Number, DataLength, Va, Va)) -> Result<Answer, Halt> {
    listed(lent, (dc.0, first.0, count.0), (list, out), Shape::Sides)
}
