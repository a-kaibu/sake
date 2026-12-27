//! 文章の並べ方の設定を替える。

use super::*;

/// `GdipSetStringFormatAlign(並べ方, 番号)`。
///
/// # 契約
/// - 拒む: [`change_format`] の拒むもの
/// - 後: 番号が [`LAST_ALIGN`] より大きければ InvalidParameter で何も変えない。他は替えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_string_format_align(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, value): (GpFormat, EnumNumber)) -> Result<Reply, End> {
    change_format(ctx, "GdipSetStringFormatAlign", format.0, |format| {
        format.align = numbered(value.0, LAST_ALIGN)?;
        Ok(())
    })
}

/// `GdipSetStringFormatDigitSubstitution(並べ方, 言語, 置き換え方)`。
///
/// # 契約
/// - 拒む: [`change_format`] の拒むもの
/// - 後: 言語 (下の 16 ビット) と置き換え方を確かめずに替えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, LocaleNumber, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_string_format_digit_substitution(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, language, substitute): (GpFormat, LocaleNumber, EnumNumber)) -> Result<Reply, End> {
    change_format(ctx, "GdipSetStringFormatDigitSubstitution", format.0, |format| {
        let [low, high, _, _] = language.0.to_le_bytes();
        format.digits = Digits { language: u16::from_le_bytes([low, high]), substitute: substitute.0 };
        Ok(())
    })
}

/// `GdipSetStringFormatFlags(並べ方, 番号)`。
///
/// # 契約
/// - 拒む: [`change_format`] の拒むもの
/// - 後: 旗を確かめずに替えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Flags)) -> Result<Reply, End>)]
pub(super) fn set_string_format_flags(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, value): (GpFormat, Flags)) -> Result<Reply, End> {
    change_format(ctx, "GdipSetStringFormatFlags", format.0, |format| {
        format.flags = value.0;
        Ok(())
    })
}

/// `GdipSetStringFormatHotkeyPrefix(並べ方, 番号)`。
///
/// # 契約
/// - 拒む: 番号が正しいときの、[`change_format`] の拒むもの
/// - 後: 番号が [`LAST_HOTKEY`] より大きければ、並べ方が NULL でも InvalidParameter で何も変えない。他は替えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_string_format_hotkey_prefix(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, value): (GpFormat, EnumNumber)) -> Result<Reply, End> {
    match numbered(value.0, LAST_HOTKEY) {
        Ok(value) => change_format(ctx, "GdipSetStringFormatHotkeyPrefix", format.0, |format| {
            format.hotkey = value;
            Ok(())
        }),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipSetStringFormatLineAlign(並べ方, 番号)`。
///
/// # 契約
/// - 拒む: [`change_format`] の拒むもの
/// - 後: 番号が [`LAST_ALIGN`] より大きければ InvalidParameter で何も変えない。他は替えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_string_format_line_align(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, value): (GpFormat, EnumNumber)) -> Result<Reply, End> {
    change_format(ctx, "GdipSetStringFormatLineAlign", format.0, |format| {
        format.line_align = numbered(value.0, LAST_ALIGN)?;
        Ok(())
    })
}

/// `GdipSetStringFormatMeasurableCharacterRanges(並べ方, 数, 範囲の並び)`。
///
/// # 契約
/// - 拒む: [`objects::read_rows`] と [`change_format`] の拒むもの
/// - 後: 並べ方か並びが NULL なら InvalidParameter、数が [`MOST_RANGES`] より多ければ ValueOverflow で何も変えない。他は値を確かめずに替えて Ok で、負の数は 0 と同じ。並びを読めなければ access violation @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn set_string_format_measurable_character_ranges(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, count, ranges): (GpFormat, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GdipSetStringFormatMeasurableCharacterRanges";
    if format.0 == 0 || ranges.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    if count.0.cast_signed() > MOST_RANGES {
        return Ok(Status::ValueOverflow.reply());
    }
    match objects::read_rows(ctx, API, (ranges, counted(count.0.cast_signed())))? {
        Ok(ranges) => change_format(ctx, API, format.0, |format| {
            format.ranges = ranges.into_iter().map(|range: [u32; 2]| range.map(u32::cast_signed)).collect();
            Ok(())
        }),
        Err(reply) => Ok(reply),
    }
}

/// `GdipSetStringFormatTabStops(並べ方, 始めの幅, 数, 位置の並び)`。
///
/// # 契約
/// - 拒む: [`held_format`]・[`objects::read_rows`]・[`change_format`] の拒むもの
/// - 後: 位置の並びが NULL なら InvalidParameter、数が 0 以下なら何も変えずに Ok、他は [`Format::set_stops`] の答え。並びを読めなければ access violation @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Real, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn set_string_format_tab_stops(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, first, count, stops): (GpFormat, Real, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GdipSetStringFormatTabStops";
    if stops.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    held_format(ctx, API, format.0)?;
    match objects::read_rows(ctx, API, (stops, counted(count.0.cast_signed())))? {
        Ok(stops) => change_format(ctx, API, format.0, |format| format.set_stops(first, stops.into_iter().map(|[stop]| Real::from_bits(stop)).collect())),
        Err(reply) => Ok(reply),
    }
}

/// `GdipSetStringFormatTrimming(並べ方, 番号)`。
///
/// # 契約
/// - 拒む: 番号が正しいときの、[`change_format`] の拒むもの
/// - 後: 番号が [`LAST_TRIMMING`] より大きければ、並べ方が NULL でも InvalidParameter で何も変えない。他は替えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_string_format_trimming(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, value): (GpFormat, EnumNumber)) -> Result<Reply, End> {
    match numbered(value.0, LAST_TRIMMING) {
        Ok(value) => change_format(ctx, "GdipSetStringFormatTrimming", format.0, |format| {
            format.trimming = value;
            Ok(())
        }),
        Err(status) => Ok(status.reply()),
    }
}
