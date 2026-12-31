//! DC のフォントで測る高さと幅 (user32 の DrawTextW と gdi32 の寸法の関数)。

use sake_kernel32_core::codepage::cp932::{self, Encoded};
use sake_kernel32_core::codepage::{self, CodePage};
use sake_num::{Absent, OrAbsent};
use sake_winapi::step::Halt;

use super::{Ruler, is_measured_pair};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::fonted::{default_font, memfont, memfont_halt, raster};
use crate::lettering::{Lettering, refused, system_halt, translated};
use crate::runs::{Pen, Plain};
use crate::state::DcState;
use crate::stockraster::Raster;
use crate::typeface::{control, linked, metrics, system, truetype};
use crate::typeset::Spacing;

/// DC の状態。
fn state(fonts: &dyn Lettering, dc: u32) -> Result<&DcState, Halt> {
    fonts.state(Hgdi(dc)).ok_or_else(|| refused(Gdi32Case::NotDc))
}

/// 値を LONG の範囲に収める。
fn narrow(value: i64) -> Result<i32, Halt> {
    i32::try_from(value).map_err(|_| refused(Gdi32Case::TooWide))
}

/// 点の文字のフォントで並べた文字列の、バイトごとの終わりの位置 (2 バイトの字は両方のバイトに同じ値)。
pub(crate) fn raster_ends(font: &Raster, text: &[u8], extra: i32) -> Result<Vec<i64>, Halt> {
    let mut ends = Vec::with_capacity(text.len());
    let mut end = Pen::default();
    for (step, bytes) in font.steps(text, extra != 0).map_err(refused)? {
        end = end.forward(Spacing { width: step, extra: i64::from(extra) }).ok_or_else(|| refused(Gdi32Case::TooWide))?;
        ends.extend(core::iter::repeat_n(end.0, bytes));
    }
    Ok(ends)
}

/// DC に選んだ点の文字のフォント (文字の間隔が 0 のもの)。
fn dotted(fonts: &dyn Lettering, dc: u32) -> Result<&Raster, Halt> {
    translated(fonts, dc)?;
    let font = raster(fonts, dc).ok_or_else(|| refused(Gdi32Case::NonDefaultFont))?;
    if state(fonts, dc)?.attributes.extra() != 0 {
        return Err(refused(Gdi32Case::UnmeasuredSystemFont));
    }
    Ok(font)
}

/// 既定のフォントの文字の高さ (tmHeight)。点の文字のファイルを添えていなくても決まる。
///
/// # 契約
/// - 後: 932 のプロセスは 18、1252 のプロセスは 16 @test(the_stock_heights_follow_the_code_page) @test(sake::guests japan::gditext::the_japanese_host_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
#[must_use]
pub const fn default_height(code_page: CodePage) -> i32 {
    match code_page {
        CodePage::Japanese => metrics::HEIGHT.cast_signed(),
        CodePage::Western => 16,
    }
}

/// DrawTextW が使う、DC に選んだフォントの文字の列の高さと平均の幅。
///
/// # 契約
/// - 拒む: DC でないハンドルは NotDc、機械のフォントでもビットマップの書体でもなければ NonDefaultFont、[`Ruler::of`] の拒むもの
/// - 後: tmHeight と tmAveCharWidth @test(the_measures_of_a_dc_less_table_are_refused) @test(sake::guests japan::drawcalc::the_japanese_host_matches_windows)
pub fn cell(fonts: &dyn Lettering, dc: u32) -> Result<(i32, i32), Halt> {
    state(fonts, dc)?;
    if let Some(ruler) = Ruler::of(fonts, dc)? {
        return ruler.cell(fonts);
    }
    let [height, _, _, _, _, average, ..] = dotted(fonts, dc)?.longs;
    Ok((narrow(height)?, narrow(average)?))
}

/// 幅を測った日本語の文字 `unit` か (CP932 の半角カナか [`is_measured_pair`] の二バイトになる)。
///
/// # 契約
/// - 後: 測った文字なら真 @test(half_width_kana_are_measured) @test(sake::guests japan::linkdraw::the_japanese_host_matches_windows)
#[must_use]
pub fn is_measured_letter(unit: u16) -> bool {
    match cp932::encode(unit, false) {
        Encoded::One(byte) => matches!(byte, 0xA1..=0xDF),
        Encoded::Two(first, trail) => is_measured_pair(first, trail),
        Encoded::Default => false,
    }
}

/// DrawTextW が使う、UTF-16 の文字 `unit` の幅。
///
/// # 契約
/// - 拒む: [`cell`] の拒むもの、日本語版 Windows で測っていない制御文字は ControlCharacter、測っていない文字は NonAsciiCharacter
/// - 後: 印字できる ASCII は ANSI の同じ文字の幅、制御文字は [`control::advance`]、日本語の文字は機械のフォントなら [`system::advance`]、ビットマップの書体なら結んだ書体の [`linked::advance`] @test(the_measures_of_a_dc_less_table_are_refused) @test(sake::guests japan::wiztext::the_japanese_host_matches_windows) @test(sake::guests japan::linkdraw::the_japanese_host_matches_windows) @test(sake::guests japan::wizlines::the_japanese_host_matches_windows)
pub fn letter(fonts: &dyn Lettering, dc: u32, code_page: CodePage, unit: u16) -> Result<i32, Halt> {
    let Some(ruler) = Ruler::of(fonts, dc)? else {
        let font = dotted(fonts, dc)?;
        let bytes = codepage::ansi(&[unit], code_page).ok_or_else(|| refused(Gdi32Case::NonAsciiCharacter))?;
        let end = raster_ends(font, &bytes, 0)?.last().copied().absent(Absent::PastEnd, 0);
        return narrow(end);
    };
    let japanese = code_page == CodePage::Japanese;
    if let Ok(byte) = u8::try_from(unit)
        && byte.is_ascii()
    {
        if !byte.is_ascii_control() {
            return ruler.width(fonts, &[byte]);
        }
        let (ppem, bold) = ruler.scale(fonts)?;
        return control::advance(ppem, bold, unit).filter(|_| japanese).ok_or_else(|| refused(Gdi32Case::ControlCharacter));
    }
    // 機械のフォントでは、NEC の特殊文字の ① と Ⅳ の幅も測った (guest/wizlines.ja-golden)。
    let measured = is_measured_letter(unit) || matches!(ruler, Ruler::System(..)) && matches!(unit, 0x2460 | 0x2163);
    if !japanese || !measured {
        return Err(refused(Gdi32Case::NonAsciiCharacter));
    }
    match ruler {
        Ruler::System(face, logical) => system::advance(fonts.files(), face, logical, u32::from(unit)),
        Ruler::Raster => linked::advance(fonts.files(), unit),
    }
    .map_err(system_halt)
}

/// 既定のフォント (SYSTEM_FONT) の文字の列の高さと、文字 `letters` ごとの幅。
///
/// # 契約
/// - 拒む: コードページに無い文字と、制御文字は `None`
/// - 後: 高さと、文字と同じ数の幅 (GetTextExtentPoint32A の幅) @test(the_stock_widths_match_the_count) @test(sake::guests japan::wizedit::the_japanese_host_matches_windows)
#[must_use]
pub fn stock(code_page: CodePage, letters: &[u16]) -> Option<(i32, Vec<i32>)> {
    let mut widths = Vec::with_capacity(letters.len());
    for letter in letters {
        let bytes = codepage::ansi(core::slice::from_ref(letter), code_page)?;
        widths.push(metrics::measure_system(&bytes, false)?.width.cast_signed());
    }
    Some((default_height(code_page), widths))
}

/// DC `dc` の選んだフォントでの文字列 `bytes` の幅と、文字の高さ (TEXTMETRICA の tmHeight)。
///
/// # 契約
/// - 拒む: DC でないハンドル、既定でもメモリのフォントでも機械のフォントでもビットマップの書体でもないフォント、制御文字 (0x00-0x1F・0x7F)、
///   [`Ruler::of`]・[`Ruler::width`] の拒むもの
/// - 後: 幅は、機械のフォントとビットマップの書体は [`Ruler::width`] (Windows 実機 guest/sysfont.golden の letters)、既定のフォントは ASCII の幅の表の和
///   (cp932 の lead byte と続くバイトの対は一律 16、0x80-0xFF の単バイトは測った表。文字の間隔が 0 でなければ文字ごとに間隔を足す)。空の文字列は 0。高さは文字列に依らない @test(the_measures_of_a_dc_less_table_are_refused) @test(sake::guests gditext::the_default_host_matches_windows) @test(sake::guests drawtext::the_default_host_matches_windows)
pub fn size(fonts: &dyn Lettering, dc: u32, bytes: &[u8]) -> Result<(i32, i32), Halt> {
    translated(fonts, dc)?;
    if let Some((ttf, logical)) = memfont(fonts, dc) {
        let extra = i64::from(state(fonts, dc)?.attributes.extra());
        let width = if bytes.is_empty() { 0 } else { metrics::measure_memfont(ttf, logical, bytes, extra, false).map_err(memfont_halt)?.width };
        let measured = truetype::metrics(ttf, logical).ok_or_else(|| refused(Gdi32Case::FontSizeUndetermined))?;
        return Ok((narrow(width)?, narrow(measured.first().copied().absent(Absent::Empty, 0))?));
    }
    if let Some(ruler) = Ruler::of(fonts, dc)? {
        let width = if bytes.is_empty() { 0 } else { ruler.width(fonts, bytes)? };
        return Ok((width, ruler.height(fonts)?));
    }
    let extra = state(fonts, dc)?.attributes.extra();
    if let Some(font) = raster(fonts, dc) {
        let ends = raster_ends(font, bytes, extra)?;
        let [height, ..] = font.longs;
        return Ok((ends.last().copied().map(narrow).absent(Absent::Empty, Ok(0))?, narrow(height)?));
    }
    default_font(fonts, dc)?;
    let (width, chars) = if bytes.is_empty() {
        (0, 0)
    } else {
        let measured = metrics::measure_system(bytes, false).ok_or_else(|| refused(Gdi32Case::ControlCharacter))?;
        (measured.width, measured.chars)
    };
    Ok((Plain { width, chars }.spaced(extra), metrics::HEIGHT.cast_signed()))
}
