//! 文章の並べ方の設定を読む。

use super::*;

/// `GdipGetStringFormatAlign(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: 出力先があって並べ方が NULL なら `NullFormat`、表に無いポインタなら `UnknownObject`
/// - 後: 出力先が NULL なら InvalidParameter、他は行の向きの位置の番号を書いて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn get_string_format_align(mut state: State<'_>, (format, out): (GpFormat, Va)) -> Result<Answer, Halt> {
    state.tell(format, out, |format| Ok(format.align))
}

/// `GdipGetStringFormatFlags(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: 出力先があって並べ方が NULL なら `NullFormat`、表に無いポインタなら `UnknownObject`
/// - 後: 出力先が NULL なら InvalidParameter、他は旗を書いて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn get_string_format_flags(mut state: State<'_>, (format, out): (GpFormat, Va)) -> Result<Answer, Halt> {
    state.tell(format, out, |format| Ok(format.flags))
}

/// `GdipGetStringFormatHotkeyPrefix(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: 出力先があって並べ方が NULL なら `NullFormat`、表に無いポインタなら `UnknownObject`
/// - 後: 出力先が NULL なら InvalidParameter、他は& の扱いの番号を書いて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn get_string_format_hotkey_prefix(mut state: State<'_>, (format, out): (GpFormat, Va)) -> Result<Answer, Halt> {
    state.tell(format, out, |format| Ok(format.hotkey))
}

/// `GdipGetStringFormatLineAlign(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: 出力先があって並べ方が NULL なら `NullFormat`、表に無いポインタなら `UnknownObject`
/// - 後: 出力先が NULL なら InvalidParameter、他は行の並ぶ向きの位置の番号を書いて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn get_string_format_line_align(mut state: State<'_>, (format, out): (GpFormat, Va)) -> Result<Answer, Halt> {
    state.tell(format, out, |format| Ok(format.line_align))
}

/// `GdipGetStringFormatTrimming(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: 出力先があって並べ方が NULL なら `NullFormat`、表に無いポインタなら `UnknownObject`
/// - 後: 出力先が NULL なら InvalidParameter、他は入りきらない文字の削り方の番号を書いて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn get_string_format_trimming(mut state: State<'_>, (format, out): (GpFormat, Va)) -> Result<Answer, Halt> {
    state.tell(format, out, |format| Ok(format.trimming))
}

/// `GdipGetStringFormatDigitSubstitution(並べ方, 言語の出力先, 置き換え方の出力先)`。
///
/// # 契約
/// - 拒む: NULL の並べ方なら `NullFormat`、表に無いポインタなら `UnknownObject`
/// - 後: NULL でない出力先へ、言語 (16 ビット) と置き換え方を書いて Ok。書けなければ access violation @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn get_string_format_digit_substitution(mut state: State<'_>, (format, language, substitute): (GpFormat, Va, Va)) -> Result<Answer, Halt> {
    let digits = state.format(format)?.digits;
    if language.get() != 0 {
        state.guest.write(language, &digits.language.to_le_bytes())?;
    }
    if substitute.get() != 0 {
        state.guest.write(substitute, &digits.substitute.to_le_bytes())?;
    }
    Ok(answer(Status::Ok))
}

/// `GdipGetStringFormatMeasurableCharacterRangeCount(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、数が 32 ビットに入らなければ `ManyPoints`
/// - 後: 並べ方か出力先が NULL なら InvalidParameter、他は測る範囲の数を書いて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn get_string_format_measurable_character_range_count(mut state: State<'_>, (format, out): (GpFormat, Va)) -> Result<Answer, Halt> {
    if format.0 == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    state.tell(format, out, |format| number(format.ranges.len()))
}

/// `GdipGetStringFormatTabStopCount(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: 出力先があって並べ方が NULL なら `NullFormat`、表に無いポインタなら `UnknownObject`、数が 32 ビットに入らなければ `ManyPoints`
/// - 後: 出力先が NULL なら InvalidParameter、他はタブの位置の数を書いて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn get_string_format_tab_stop_count(mut state: State<'_>, (format, out): (GpFormat, Va)) -> Result<Answer, Halt> {
    state.tell(format, out, |format| number(format.stops.len()))
}

fn number(len: usize) -> Result<u32, Halt> {
    u32::try_from(len).map_err(|_| Halt::Refused(GdiplusCase::ManyPoints.into()))
}

/// `GdipGetStringFormatTabStops(並べ方, 数, 始めの幅の出力先, 位置の出力先)`。
///
/// # 契約
/// - 拒む: NULL の並べ方なら `NullFormat`、表に無いポインタなら `UnknownObject`、数が負なら `NegativeStops`
/// - 後: どちらかの出力先が NULL なら InvalidParameter、他は始めの幅と、数を超えない前の方の位置を書いて Ok。持つ数より後には触れない。書けなければ access violation @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub fn get_string_format_tab_stops(mut state: State<'_>, (format, count, first, stops): (GpFormat, DataLength, Va, Va)) -> Result<Answer, Halt> {
    if first.get() == 0 || stops.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let held = state.format(format)?;
    let room = usize::try_from(count.0.cast_signed()).map_err(|_| Halt::Refused(GdiplusCase::NegativeStops.into()))?;
    let (start, found) = (held.first_stop, held.stops.iter().take(room).copied().collect::<Vec<_>>());
    state.guest.write(first, &start.bits().to_le_bytes())?;
    let mut at = stops;
    for stop in found {
        state.guest.write(at, &stop.bits().to_le_bytes())?;
        at = at.wrapping_add(4);
    }
    Ok(answer(Status::Ok))
}
