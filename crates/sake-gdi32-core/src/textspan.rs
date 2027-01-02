//! UTF-16 の文字列の幅と高さ: GetTextExtentPointW・GetTextExtentPoint32W・GetTextExtentExPointW。
//!
//! 規則は CI の Windows で、メモリのフォントと MS ゴシックの三つの面を測った (guest/textspan.golden、docs/measured/gdi32.md)。

use sake_geom::Size;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{DataLength, Extent, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::fonted::{Fonted, fonted, system_face};
use crate::lettering::{Lettered, Lettering, is_no_dc, read_units, refused, translated, written_true};
use crate::runs::{Pen, fitting, stepped};
use crate::smooth::text_trace;
use crate::typeface::system::japanese::japanese_scale;
use crate::typeface::{control, wire};
use crate::typeset::Spacing;

#[cfg(test)]
mod tests;

/// 測った文字列。
pub(crate) struct Measured {
    /// 各々の字の終わりまでの幅。
    pub(crate) ends: Vec<i32>,
    /// 行の高さ。
    pub(crate) height: i32,
    /// 負の最大の幅を、限りの無い幅と読むか (1252 の SYSTEM_FONT)。
    endless: bool,
}

/// `dc` のフォントで幅の無いタブ・CR・LF か ([`control::is_flat`])。
fn flat(fonts: &dyn Lettering, dc: u32, unit: u16) -> bool {
    translated(fonts, dc).ok().and_then(|()| system_face(fonts, dc)).and_then(|(face, logical)| japanese_scale(fonts.files(), face, logical).ok()).is_some_and(|(ppem, bold)| control::is_flat(ppem, bold, unit))
}

/// `dc` のフォントで測った文字列 `text`。
///
/// [`flat`] でない制御文字とサロゲート、面に無い字 (Windows は機械につないだ別のフォントの字を使う)、機械のフォントの負の間隔は断る。
pub(crate) fn measured(fonts: &dyn Lettering, dc: u32, text: &[u16]) -> Result<Measured, Halt> {
    let too_wide = || refused(Gdi32Case::TooWide);
    let extra = fonts.state(Hgdi(dc)).ok_or_else(|| refused(Gdi32Case::NotDc))?.attributes.extra();
    let font = fonted(fonts, dc)?;
    let height = font.height()?;
    if let Fonted::Raster(raster) = font {
        let mut ends = Vec::with_capacity(text.len());
        let mut end = Pen::default();
        for unit in text {
            let step = raster.unit_step(*unit, extra != 0).map_err(refused)?;
            end = end.forward(Spacing { width: step, extra: i64::from(extra) }).ok_or_else(too_wide)?;
            ends.push(i32::try_from(end.0).map_err(|_| too_wide())?);
        }
        return Ok(Measured { ends, height, endless: true });
    }
    if extra < 0 && matches!(font, Fonted::Machine(..)) {
        return Err(refused(Gdi32Case::UnmeasuredSystemFont));
    }
    let (mut end, mut ends) = (0i32, Vec::with_capacity(text.len()));
    for unit in text {
        match unit {
            0..=0x1F | 0x7F if extra == 0 && flat(fonts, dc, *unit) => {
                ends.push(end);
                continue;
            }
            0..=0x1F | 0x7F => return Err(refused(Gdi32Case::ControlCharacter)),
            0xD800..=0xDFFF => return Err(refused(Gdi32Case::UnmeasuredCharacter)),
            _ => {}
        }
        let width = font.own_width(u32::from(*unit))?;
        end = stepped(end, Spacing { width: i64::from(width), extra: i64::from(extra) }).ok_or_else(too_wide)?;
        ends.push(end);
    }
    Ok(Measured { ends, height, endless: false })
}

/// SIZE を書いて TRUE を返し、最後のエラーを 0 にする。
fn sized(lent: &mut Lettered<'_>, out: Va, found: &Measured) -> Result<Answer, Halt> {
    let width = found.ends.last().copied().absent(Absent::Empty, 0);
    written_true(lent, out, &wire::size_bytes(Size { width, height: found.height }))?;
    Ok(Answer::fail(WinError::SUCCESS, 1))
}

/// 幅と高さを書く二つの関数の答え。
///
/// Windows は ASCII だけの文字列を別の道で測るので、DC でないハンドルのエラーが文字で違う。
fn spanned(mut lent: Lettered<'_>, (dc, text, len, out): (u32, Va, u32, Va)) -> Result<Answer, Halt> {
    let units = read_units(&mut lent.guest, text, len)?;
    if units.is_empty() {
        return written_true(&mut lent, out, &wire::size_bytes(Size { width: 0, height: 0 }));
    }
    if is_no_dc(lent.fonts, dc) {
        return Ok(match (units.iter().all(|unit| *unit < 0x80), dc) {
            (true, _) => Answer::fail(WinError::INVALID_PARAMETER, 0),
            (false, 0) => Answer::new(0),
            (false, _) => Answer::fail(WinError::INVALID_HANDLE, 0),
        });
    }
    lent.fonts.text_used(Hgdi(dc), text_trace(&units));
    let found = measured(lent.fonts, dc, &units)?;
    sized(&mut lent, out, &found)
}

/// GetTextExtentPointW と GetTextExtentPoint32W: UTF-16 の文字列の幅と高さを書いて TRUE。
///
/// 空の文字列は (DC でないハンドルでも) (0, 0) を書く。DC でないハンドルは FALSE で、ASCII だけなら ERROR_INVALID_PARAMETER、
/// 他は NULL なら最後のエラーを変えず、NULL でなければ ERROR_INVALID_HANDLE。文字を測れば最後のエラーは 0。
///
/// # Errors
///
/// 読めない文字列、測っていないフォントと字、書けない出力先。
pub fn get_text_extent_point32_w(lent: Lettered<'_>, (dc, text, len, out): (Hdc, Va, DataLength, Va)) -> Result<Answer, Halt> {
    spanned(lent, (dc.0, text, len.0, out))
}

/// GetTextExtentExPointW: UTF-16 の文字列の幅と高さと、最大の幅に収まる字の数と、そこまでの字ごとの幅。
///
/// NULL の DC は最後のエラーを変えずに FALSE。空の文字列は (DC でない生きたオブジェクトでも) 収まる数 0 と (0, 0) を書いて TRUE。
/// DC でない生きたオブジェクトは ERROR_INVALID_HANDLE で FALSE。他は最後のエラーを 0 にし、最大の幅が負なら (1252 の SYSTEM_FONT
/// は限りの無い幅と読み、他は) (収まる数の出力先があれば) 何も書かずに FALSE、負でなければ収まる数・そこまでの幅・全体の寸法を
/// 書いて TRUE。収まる数の出力先が NULL なら最大の幅は見ず、全ての字の幅を書く。
///
/// # Errors
///
/// 読めない文字列、測っていないフォントと字、書けない出力先。
pub fn get_text_extent_ex_point_w(mut lent: Lettered<'_>, (dc, text, len, most, fit, steps, out): (Hdc, Va, DataLength, Extent, Va, Va, Va)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::new(0));
    }
    let units = read_units(&mut lent.guest, text, len.0)?;
    if units.is_empty() {
        if fit.get() != 0 {
            written_true(&mut lent, fit, &[0; 4])?;
        }
        return written_true(&mut lent, out, &wire::size_bytes(Size { width: 0, height: 0 }));
    }
    if is_no_dc(lent.fonts, dc.0) {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    lent.fonts.text_used(Hgdi(dc.0), text_trace(&units));
    let found = measured(lent.fonts, dc.0, &units)?;
    let most = most.0;
    if fit.get() != 0 && most < 0 && !found.endless {
        return Ok(Answer::fail(WinError::SUCCESS, 0));
    }
    let count = if fit.get() == 0 || most < 0 { found.ends.len() } else { fitting(&found.ends, most) };
    if fit.get() != 0 {
        let count = u32::try_from(count).map_err(|_| refused(Gdi32Case::TooWide))?;
        written_true(&mut lent, fit, &count.to_le_bytes())?;
    }
    if steps.get() != 0 && count != 0 {
        let mut bytes = Vec::new();
        for end in found.ends.iter().take(count) {
            bytes.extend_from_slice(&end.to_le_bytes());
        }
        written_true(&mut lent, steps, &bytes)?;
    }
    sized(&mut lent, out, &found)
}
