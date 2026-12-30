//! 文章の並べ方の設定を替える。

use sake_gdiplus_rules::format::{Digits, LAST_ALIGN, LAST_HOTKEY, LAST_TRIMMING, MOST_RANGES, numbered};
use sake_vector::real::Real;
use sake_winapi::args::EnumNumber;

use super::*;

/// `GdipSetStringFormatAlign(並べ方, 番号)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、NULL の並べ方なら `NullFormat`
/// - 後: 番号が [`LAST_ALIGN`] より大きければ InvalidParameter で何も変えない。他は替えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn set_string_format_align(mut state: State<'_>, (format, value): (GpFormat, EnumNumber)) -> Result<Answer, Halt> {
    state.change(format, |format| {
        format.align = numbered(value.0, LAST_ALIGN)?;
        Ok(())
    })
}

/// `GdipSetStringFormatLineAlign(並べ方, 番号)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、NULL の並べ方なら `NullFormat`
/// - 後: 番号が [`LAST_ALIGN`] より大きければ InvalidParameter で何も変えない。他は替えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn set_string_format_line_align(mut state: State<'_>, (format, value): (GpFormat, EnumNumber)) -> Result<Answer, Halt> {
    state.change(format, |format| {
        format.line_align = numbered(value.0, LAST_ALIGN)?;
        Ok(())
    })
}

/// `GdipSetStringFormatHotkeyPrefix(並べ方, 番号)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、NULL の並べ方なら `NullFormat`
/// - 後: 番号が [`LAST_HOTKEY`] より大きければ、並べ方が NULL でも InvalidParameter で何も変えない。他は替えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn set_string_format_hotkey_prefix(mut state: State<'_>, (format, value): (GpFormat, EnumNumber)) -> Result<Answer, Halt> {
    match numbered(value.0, LAST_HOTKEY) {
        Ok(value) => state.change(format, |format| {
            format.hotkey = value;
            Ok(())
        }),
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipSetStringFormatTrimming(並べ方, 番号)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、NULL の並べ方なら `NullFormat`
/// - 後: 番号が [`LAST_TRIMMING`] より大きければ、並べ方が NULL でも InvalidParameter で何も変えない。他は替えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn set_string_format_trimming(mut state: State<'_>, (format, value): (GpFormat, EnumNumber)) -> Result<Answer, Halt> {
    match numbered(value.0, LAST_TRIMMING) {
        Ok(value) => state.change(format, |format| {
            format.trimming = value;
            Ok(())
        }),
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipSetStringFormatDigitSubstitution(並べ方, 言語, 置き換え方)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、NULL の並べ方なら `NullFormat`
/// - 後: 言語 (下の 16 ビット) と置き換え方を確かめずに替えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn set_string_format_digit_substitution(mut state: State<'_>, (format, language, substitute): (GpFormat, LocaleNumber, EnumNumber)) -> Result<Answer, Halt> {
    state.change(format, |format| {
        let [low, high, _, _] = language.0.to_le_bytes();
        format.digits = Digits { language: u16::from_le_bytes([low, high]), substitute: substitute.0 };
        Ok(())
    })
}

/// `GdipSetStringFormatFlags(並べ方, 旗)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、NULL の並べ方なら `NullFormat`
/// - 後: 旗を確かめずに替えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn set_string_format_flags(mut state: State<'_>, (format, value): (GpFormat, Flags)) -> Result<Answer, Halt> {
    state.change(format, |format| {
        format.flags = value.0;
        Ok(())
    })
}

/// `GdipSetStringFormatMeasurableCharacterRanges(並べ方, 数, 範囲の並び)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 並べ方か並びが NULL なら InvalidParameter、数が [`MOST_RANGES`] より多ければ ValueOverflow で何も変えない。他は値を確かめずに替えて Ok で、負の数は 0 と同じ。並びを読めなければ access violation @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn set_string_format_measurable_character_ranges(mut state: State<'_>, (format, count, ranges): (GpFormat, DataLength, Va)) -> Result<Answer, Halt> {
    if format.0 == 0 || ranges.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    if count.0.cast_signed() > MOST_RANGES {
        return Ok(answer(Status::ValueOverflow));
    }
    let read = rows::<2>(&mut state.guest, ranges, counted(count))?;
    state.change(format, |format| {
        format.ranges = read.into_iter().map(|range| range.map(u32::cast_signed)).collect();
        Ok(())
    })
}

/// `GdipSetStringFormatTabStops(並べ方, 始めの幅, 数, 位置の並び)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、NULL の並べ方なら `NullFormat`
/// - 後: 位置の並びが NULL なら InvalidParameter、数が 0 以下なら何も変えずに Ok、他は [`Format::set_stops`] の答え。並びを読めなければ access violation @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn set_string_format_tab_stops(mut state: State<'_>, (format, first, count, stops): (GpFormat, Real, DataLength, Va)) -> Result<Answer, Halt> {
    if stops.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    state.format(format)?;
    let read = rows::<1>(&mut state.guest, stops, counted(count))?;
    state.change(format, |format| format.set_stops(first, read.into_iter().map(|[stop]| Real::from_bits(stop)).collect()))
}
