//! 文章の並べ方の設定を読む。

use super::*;

/// `GdipGetStringFormatAlign(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_format`] の拒むもの
/// - 後: [`tell_format`] の答えで、行の向きの位置の番号 @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
pub(super) fn get_string_format_align(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
    tell_format(ctx, "GdipGetStringFormatAlign", (format.0, out), |format| Ok(format.align))
}

/// `GdipGetStringFormatDigitSubstitution(並べ方, 言語の出力先, 置き換え方の出力先)`。
///
/// # 契約
/// - 拒む: [`held_format`] の拒むもの、kome の失敗なら `End`
/// - 後: NULL でない出力先へ、言語 (16 ビット) と置き換え方を書いて Ok。書けなければ access violation @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_string_format_digit_substitution(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, language, substitute): (GpFormat, Va, Va)) -> Result<Reply, End> {
    let digits = held_format(ctx, "GdipGetStringFormatDigitSubstitution", format.0)?.digits;
    let written = abi::batch(ctx.process(), ctx.env(), |memory| {
        if language.get() != 0 {
            memory.write(language, &digits.language.to_le_bytes())?;
        }
        if substitute.get() != 0 {
            memory.write_u32(substitute, digits.substitute)?;
        }
        Ok(())
    })?;
    Ok(Reply::after(ctx.or_raise(written), Status::Ok.reply()))
}

/// `GdipGetStringFormatFlags(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_format`] の拒むもの
/// - 後: [`tell_format`] の答えで、旗の番号 @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
pub(super) fn get_string_format_flags(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
    tell_format(ctx, "GdipGetStringFormatFlags", (format.0, out), |format| Ok(format.flags))
}

/// `GdipGetStringFormatHotkeyPrefix(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_format`] の拒むもの
/// - 後: [`tell_format`] の答えで、& の扱いの番号 @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
pub(super) fn get_string_format_hotkey_prefix(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
    tell_format(ctx, "GdipGetStringFormatHotkeyPrefix", (format.0, out), |format| Ok(format.hotkey))
}

/// `GdipGetStringFormatLineAlign(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_format`] の拒むもの
/// - 後: [`tell_format`] の答えで、行の並ぶ向きの位置の番号 @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
pub(super) fn get_string_format_line_align(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
    tell_format(ctx, "GdipGetStringFormatLineAlign", (format.0, out), |format| Ok(format.line_align))
}

/// `GdipGetStringFormatMeasurableCharacterRangeCount(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_format`] の拒むもの、数が 32 ビットに入らなければ `ManyPoints`
/// - 後: 並べ方が NULL なら InvalidParameter、他は [`tell_format`] の答えで、測る範囲の数 @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
pub(super) fn get_string_format_measurable_character_range_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetStringFormatMeasurableCharacterRangeCount";
    if format.0 == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    tell_format(ctx, API, (format.0, out), |format| u32::try_from(format.ranges.len()).map_err(|_| unsupported(API, GdiplusCase::ManyPoints)))
}

/// `GdipGetStringFormatTabStopCount(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_format`] の拒むもの、数が 32 ビットに入らなければ `ManyPoints`
/// - 後: [`tell_format`] の答えで、タブの位置の数 @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
pub(super) fn get_string_format_tab_stop_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetStringFormatTabStopCount";
    tell_format(ctx, API, (format.0, out), |format| u32::try_from(format.stops.len()).map_err(|_| unsupported(API, GdiplusCase::ManyPoints)))
}

/// `GdipGetStringFormatTabStops(並べ方, 数, 始めの幅の出力先, 位置の出力先)`。
///
/// # 契約
/// - 拒む: [`held_format`] の拒むもの、数が負なら `NegativeStops`、kome の失敗なら `End`
/// - 後: どちらかの出力先が NULL なら InvalidParameter、他は始めの幅と、数を超えない前の方の位置を書いて Ok。持つ数より後には触れない。書けなければ access violation @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_string_format_tab_stops(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, count, first, stops): (GpFormat, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetStringFormatTabStops";
    if first.get() == 0 || stops.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let held = held_format(ctx, API, format.0)?;
    let room = usize::try_from(count.0.cast_signed()).map_err(|_| unsupported(API, GdiplusCase::NegativeStops))?;
    let written = abi::batch(ctx.process(), ctx.env(), |memory| {
        memory.write_u32(first, held.first_stop.bits())?;
        let mut at = stops;
        for stop in held.stops.iter().take(room) {
            memory.write_u32(at, stop.bits())?;
            at = at.wrapping_add(4);
        }
        Ok(())
    })?;
    Ok(Reply::after(ctx.or_raise(written), Status::Ok.reply()))
}

/// `GdipGetStringFormatTrimming(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_format`] の拒むもの
/// - 後: [`tell_format`] の答えで、入りきらない文字の削り方の番号 @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
pub(super) fn get_string_format_trimming(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
    tell_format(ctx, "GdipGetStringFormatTrimming", (format.0, out), |format| Ok(format.trimming))
}
