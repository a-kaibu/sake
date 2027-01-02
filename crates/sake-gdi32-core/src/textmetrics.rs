//! 選んだフォントの寸法の関数: GetTextMetricsA・GetTextMetricsW。
//!
//! 規則は CI の Windows で測った (guest/gditext.golden、guest/fontfilew.ja-golden の metrics、docs/measured/gdi32.md)。

use sake_font::ttf::Ttf;
use sake_winapi::args::Hdc;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::fonted::{default_font, memfont, raster, sans_serif, system_face};
use crate::lettering::{Lettered, Lettering, written_true, refused, system_halt, translated};
use crate::ruler;
use crate::logfont::Font;
use crate::measured;
use crate::typeface::system::{self, SystemError};
use crate::typeface::{metrics, sansserif, truetype, wire};

#[cfg(test)]
mod tests;

/// 寸法の値を WIN32 の LONG にする。
fn longs(values: [i64; 11]) -> Result<[i32; 11], Halt> {
    wire::longs(values).ok_or_else(|| refused(Gdi32Case::TooWide))
}

/// 登録したフォントの TEXTMETRIC の 11 個の LONG と斜体のバイト ([`truetype::metrics`]、overhang 0、縦横比 96)。
fn memfont_longs(ttf: &Ttf, logical: &Font) -> Result<([i64; 11], u8), Halt> {
    let m = truetype::metrics(ttf, logical).ok_or_else(|| refused(Gdi32Case::FontSizeUndetermined))?;
    let italic = if m[8] == 0 { 0 } else { 0xFF };
    Ok(([m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], 0, 96, 96], italic))
}

/// 機械のフォントの TEXTMETRIC の 11 個の LONG (行間と overhang は 0、縦横比 96)。
///
/// # 契約
/// - 後: 寸法 `m` を並べた LONG @test(the_machine_longs_keep_the_measures) @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests japan::fontfilew::the_japanese_host_matches_windows)
#[must_use]
pub fn system_longs(m: &system::Metrics) -> [i64; 11] {
    [m.height, m.ascent, m.descent, m.internal, m.external, m.average, m.maximum, m.weight, 0, 96, 96].map(i64::from)
}

/// DC に選んだフォントの tmHeight と tmAveCharWidth。登録した TrueType の書体はその寸法、他は [`ruler::cell`]。
///
/// # 契約
/// - 拒む: [`memfont_longs`] か [`ruler::cell`] の拒むもの
/// - 後: 二つの寸法 @test(sake::guests tabpaint::the_default_host_matches_windows) @test(sake::guests sheeticon::the_default_host_matches_windows)
pub fn line_cell(fonts: &dyn Lettering, dc: u32) -> Result<(i32, i32), Halt> {
    let Some((ttf, logical)) = memfont(fonts, dc) else { return ruler::cell(fonts, dc) };
    let (values, _) = memfont_longs(ttf, logical)?;
    let [height, _, _, _, _, average, ..] = longs(values)?;
    Ok((height, average))
}

/// GetTextMetricsA: TEXTMETRICA の 53 バイトを書いて TRUE。
///
/// 11 個の LONG と 9 個の BYTE (機械のフォントは [`system::metrics`] の寸法、
/// overhang・斜体・下線・打ち消し線は 0、縦横比は 96)。構造体の末尾の padding (3 バイト) は書かない。NULL の DC は
/// ERROR_INVALID_HANDLE で FALSE。最後のエラーは変えない。
///
/// # Errors
///
/// NULL でも DC でもないハンドル、測っていないフォント、書けない出力先。
pub fn get_text_metrics_a(mut lent: Lettered<'_>, (dc, out): (Hdc, Va)) -> Result<Answer, Halt> {
    if let Some(font) = measured::selected(lent.fonts, dc.0, lent.code_page) {
        let mut bytes: Vec<u8> = font.wide.iter().take(11).flat_map(|word| word.to_le_bytes()).collect();
        bytes.extend_from_slice(&font.tail);
        return written_true(&mut lent, out, &bytes);
    }
    translated(lent.fonts, dc.0)?;
    if let Some((ttf, logical)) = memfont(lent.fonts, dc.0) {
        let (values, italic) = memfont_longs(ttf, logical)?;
        let bytes = wire::textmetrica_bytes(longs(values)?, [0x20, 0xff, 0x80, 0x20, italic, 0, 0, 0, 0]);
        return written_true(&mut lent, out, &bytes);
    }
    if let Some((face, logical)) = system_face(lent.fonts, dc.0) {
        let m = system::metrics(lent.fonts.files(), face, logical).map_err(system_halt)?;
        let [first, last, default, brk] = m.chars.ansi(face.code_page).ok_or_else(|| system_halt(SystemError::Unmeasured))?;
        let bytes = wire::textmetrica_bytes(longs(system_longs(&m))?, [first, last, default, brk, m.italic, 0, 0, m.pitch_and_family, m.charset]);
        // 登録したフォントの GetTextMetricsA は字の形を決めず、機械のフォントのものは決める (guest/textkeep.golden)。
        lent.fonts.used(Hgdi(dc.0));
        return written_true(&mut lent, out, &bytes);
    }
    if let Some(logical) = sans_serif(lent.fonts, dc.0) {
        if !sansserif::is_measured(logical) {
            return Err(refused(Gdi32Case::UnmeasuredSystemFont));
        }
        return written_true(&mut lent, out, &sansserif::METRICS);
    }
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    if let Some(font) = raster(lent.fonts, dc.0) {
        let bytes = wire::textmetrica_bytes(longs(font.longs)?, font.tail);
        return written_true(&mut lent, out, &bytes);
    }
    default_font(lent.fonts, dc.0)?;
    let bytes = wire::textmetrica_bytes(metrics::METRICS.map(u32::cast_signed), metrics::METRIC_BYTES);
    written_true(&mut lent, out, &bytes)
}

/// GetTextMetricsW: TEXTMETRICW の 60 バイトを書いて TRUE (Windows 実機 guest/fontfilew.ja-golden の metrics)。
///
/// LONG は
/// GetTextMetricsA と同じ (登録したフォントの太さ 0 は OS/2 の usWeightClass)、文字は [`system::wide_chars`]、形は
/// [`system::pitch_and_family`] (機械のフォントは GetTextMetricsA と同じ)、文字集合は頼んだもの、padding は 0。点の文字の
/// フォントは [`Raster::wide_chars`](crate::stockraster::Raster::wide_chars) の文字。NULL の DC は ERROR_INVALID_HANDLE で FALSE。
/// 最後のエラーは変えない。
///
/// # Errors
///
/// NULL でも DC でもないハンドル、測っていないフォント (点の文字のファイルを添えていない既定のフォントも測っていない)、
/// OS/2 の無い登録したフォント、書けない出力先。
pub fn get_text_metrics_w(mut lent: Lettered<'_>, (dc, out): (Hdc, Va)) -> Result<Answer, Halt> {
    let unmeasured = || refused(Gdi32Case::UnmeasuredWideMetrics);
    if let Some(font) = measured::selected(lent.fonts, dc.0, lent.code_page) {
        let bytes: Vec<u8> = font.wide.iter().flat_map(|word| word.to_le_bytes()).collect();
        return written_true(&mut lent, out, &bytes);
    }
    translated(lent.fonts, dc.0)?;
    if let Some((ttf, logical)) = memfont(lent.fonts, dc.0) {
        let os2 = ttf.os2.ok_or_else(unmeasured)?;
        let (mut values, italic) = memfont_longs(ttf, logical)?;
        if logical.weight() == 0 {
            values[7] = i64::from(os2.weight);
        }
        let chars = system::wide_chars(os2.char_range, logical.charset(), lent.code_page).ok_or_else(unmeasured)?;
        let pitch = system::pitch_and_family(os2.panose, ttf.fixed_pitch, lent.code_page).ok_or_else(unmeasured)?;
        let bytes = wire::textmetricw_bytes(longs(values)?, chars, [italic, 0, 0, pitch, logical.charset()]);
        return written_true(&mut lent, out, &bytes);
    }
    if let Some((face, logical)) = system_face(lent.fonts, dc.0) {
        let m = system::metrics(lent.fonts.files(), face, logical).map_err(system_halt)?;
        let chars = m.chars.wide(m.charset, lent.code_page).ok_or_else(unmeasured)?;
        let bytes = wire::textmetricw_bytes(longs(system_longs(&m))?, chars, [m.italic, 0, 0, m.pitch_and_family, m.charset]);
        return written_true(&mut lent, out, &bytes);
    }
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    if let Some(font) = raster(lent.fonts, dc.0) {
        let [_, _, _, _, italic, underline, strike, pitch, charset] = font.tail;
        let chars = font.wide_chars(lent.code_page).ok_or_else(unmeasured)?;
        let bytes = wire::textmetricw_bytes(longs(font.longs)?, chars, [italic, underline, strike, pitch, charset]);
        return written_true(&mut lent, out, &bytes);
    }
    default_font(lent.fonts, dc.0)?;
    Err(unmeasured())
}
