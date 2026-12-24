//! GDI+ の文字の並べ方 (GpStringFormat) の 22 個の関数。
//!
//! 値の規則は [`rules`] にある。Windows は NULL の並べ方を確かめない関数で NULL を読み書きして落ちるので、[`GdiplusCase::NullFormat`] で止める。
//! どの関数も最後のエラーを変えない (guest/gdipfmt.golden)。

mod rules;
#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{DataLength, EnumNumber, Flags, GpFormat, LocaleNumber};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::env::abi;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::objects;
use crate::win::real::Real;
use crate::win::gdiplus::status::Status;

use self::rules::{Digits, LAST_ALIGN, LAST_HOTKEY, LAST_TRIMMING, MOST_RANGES, numbered};
pub(in crate::win) use self::rules::{Format, Generic};

/// 文字の並べ方の関数。
pub static APIS: [Api; 22] = [
    api!(Gdiplus, "GdipCloneStringFormat", typed clone_string_format),
    api!(Gdiplus, "GdipCreateStringFormat", typed create_string_format),
    api!(Gdiplus, "GdipDeleteStringFormat", typed delete_string_format),
    api!(Gdiplus, "GdipGetStringFormatAlign", typed get_string_format_align),
    api!(Gdiplus, "GdipGetStringFormatDigitSubstitution", typed get_string_format_digit_substitution),
    api!(Gdiplus, "GdipGetStringFormatFlags", typed get_string_format_flags),
    api!(Gdiplus, "GdipGetStringFormatHotkeyPrefix", typed get_string_format_hotkey_prefix),
    api!(Gdiplus, "GdipGetStringFormatLineAlign", typed get_string_format_line_align),
    api!(Gdiplus, "GdipGetStringFormatMeasurableCharacterRangeCount", typed get_string_format_measurable_character_range_count),
    api!(Gdiplus, "GdipGetStringFormatTabStopCount", typed get_string_format_tab_stop_count),
    api!(Gdiplus, "GdipGetStringFormatTabStops", typed get_string_format_tab_stops),
    api!(Gdiplus, "GdipGetStringFormatTrimming", typed get_string_format_trimming),
    api!(Gdiplus, "GdipSetStringFormatAlign", typed set_string_format_align),
    api!(Gdiplus, "GdipSetStringFormatDigitSubstitution", typed set_string_format_digit_substitution),
    api!(Gdiplus, "GdipSetStringFormatFlags", typed set_string_format_flags),
    api!(Gdiplus, "GdipSetStringFormatHotkeyPrefix", typed set_string_format_hotkey_prefix),
    api!(Gdiplus, "GdipSetStringFormatLineAlign", typed set_string_format_line_align),
    api!(Gdiplus, "GdipSetStringFormatMeasurableCharacterRanges", typed set_string_format_measurable_character_ranges),
    api!(Gdiplus, "GdipSetStringFormatTabStops", typed set_string_format_tab_stops),
    api!(Gdiplus, "GdipSetStringFormatTrimming", typed set_string_format_trimming),
    api!(Gdiplus, "GdipStringFormatGetGenericDefault", typed string_format_get_generic_default),
    api!(Gdiplus, "GdipStringFormatGetGenericTypographic", typed string_format_get_generic_typographic),
];

/// ポインタ `handle` の並べ方。
///
/// # 契約
/// - 拒む: NULL なら `NullFormat`、[`objects::held_object`] の拒むもの
/// - 後: その並べ方の写し @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
fn held_format(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Format, End> {
    objects::held_object::<Format>(ctx, api, handle)?.map_err(|_| unsupported(api, GdiplusCase::NullFormat))
}

/// ポインタ `handle` の並べ方を `change` で変える。
///
/// # 契約
/// - 拒む: NULL なら `NullFormat`、[`objects::held_mut`] の拒むもの
/// - 後: `change` が拒めばその状態、他は変えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<F>(&mut Ctx<Gdiplus>, &str, u32, F) -> Result<Reply, End>)]
fn change_format<F: FnOnce(&mut Format) -> Result<(), Status>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, change: F) -> Result<Reply, End> {
    match objects::held_mut::<Format>(ctx, api, handle)? {
        Ok(format) => Ok(change(format).err().unwrap_or(Status::Ok).reply()),
        Err(_) => Err(unsupported(api, GdiplusCase::NullFormat)),
    }
}

/// 並べ方についての 32 ビットの答え `ask` を `out` へ書く。
///
/// # 契約
/// - 拒む: 出力先があって並べ方が NULL なら `NullFormat`、[`objects::tell`] の拒むもの
/// - 後: 出力先が NULL なら InvalidParameter、他は答えを書いて Ok。書けなければ access violation @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<F>(&mut Ctx<Gdiplus>, &str, (u32, Va), F) -> Result<Reply, End>)]
fn tell_format<F: FnOnce(&Format) -> Result<u32, End>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (format, out): (u32, Va), ask: F) -> Result<Reply, End> {
    if format == 0 && out.get() != 0 {
        return Err(unsupported(api, GdiplusCase::NullFormat));
    }
    objects::tell(ctx, api, format, out, ask)
}

/// 共有の並べ方のポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: 起きていなければ `StoppedGeneric`、[`objects::adopt_object`] の拒むもの、kome の失敗なら `End`
/// - 後: 起きていなくても出力先が NULL なら InvalidParameter、他はいつも同じポインタを書いて Ok。変えた値は GDI+ が終わるまで残る @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 共有の並べ方を作った後で、書く途中で止まる
fn give_generic(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, which: Generic, out: Va) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    if objects::stopped(ctx).is_some() {
        return Err(unsupported(api, GdiplusCase::StoppedGeneric));
    }
    let handle = match objects::held_generic(ctx, which) {
        Some(handle) => handle,
        None => objects::adopt_generic(ctx, api, which)?,
    };
    Ok(ctx.write_or_raise(out, &handle.to_le_bytes())?.err().unwrap_or(Status::Ok.reply()))
}

/// ゲストの渡した並びの数 `count` (INT)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 負の数は 0、他はその数 @test(sake::guests gdipfmt::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はゲストの値でどの値でも
fn counted(count: i32) -> usize {
    host_len(count.max(0).cast_unsigned())
}

/// `GdipCloneStringFormat(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`held_format`] と [`objects::give_object`] の拒むもの
/// - 後: 出力先が NULL なら InvalidParameter、他は同じ値の新しい並べ方のポインタを書いて Ok。共有の並べ方の写しは共有でない @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
fn clone_string_format(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCloneStringFormat";
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let copy = held_format(ctx, API, format.0)?;
    objects::give_object(ctx, API, copy, out)
}

/// `GdipCreateStringFormat(旗, 言語, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は旗をそのまま持つ [`Format::new`] のポインタを書いて Ok。言語はどの値も読み返せない @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Flags, LocaleNumber, Va)) -> Result<Reply, End>)]
fn create_string_format(ctx: &mut Ctx<'_, '_, Gdiplus>, (flags, _, out): (Flags, LocaleNumber, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateStringFormat";
    match objects::refused_output(ctx, out) {
        Some(status) => Ok(status.reply()),
        None => objects::give_object(ctx, API, Format::new(flags.0), out),
    }
}

/// `GdipDeleteStringFormat(並べ方)`。
///
/// # 契約
/// - 拒む: [`objects::discard_object`] の拒むもの
/// - 後: NULL なら InvalidParameter、共有の並べ方なら何もせずに Ok、他は消して Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat,)) -> Result<Reply, End>)]
fn delete_string_format(ctx: &mut Ctx<'_, '_, Gdiplus>, (format,): (GpFormat,)) -> Result<Reply, End> {
    const API: &str = "GdipDeleteStringFormat";
    if objects::is_generic(ctx, format.0) {
        return Ok(Status::Ok.reply());
    }
    objects::discard_object::<Format>(ctx, API, format.0)
}

/// `GdipGetStringFormatAlign(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_format`] の拒むもの
/// - 後: [`tell_format`] の答えで、行の向きの位置の番号 @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
fn get_string_format_align(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
    tell_format(ctx, "GdipGetStringFormatAlign", (format.0, out), |format| Ok(format.align))
}

/// `GdipGetStringFormatDigitSubstitution(並べ方, 言語の出力先, 置き換え方の出力先)`。
///
/// # 契約
/// - 拒む: [`held_format`] の拒むもの、kome の失敗なら `End`
/// - 後: NULL でない出力先へ、言語 (16 ビット) と置き換え方を書いて Ok。書けなければ access violation @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va, Va)) -> Result<Reply, End>)]
fn get_string_format_digit_substitution(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, language, substitute): (GpFormat, Va, Va)) -> Result<Reply, End> {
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
    Ok(ctx.or_raise(written).err().unwrap_or(Status::Ok.reply()))
}

/// `GdipGetStringFormatFlags(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_format`] の拒むもの
/// - 後: [`tell_format`] の答えで、旗の番号 @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
fn get_string_format_flags(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
    tell_format(ctx, "GdipGetStringFormatFlags", (format.0, out), |format| Ok(format.flags))
}

/// `GdipGetStringFormatHotkeyPrefix(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_format`] の拒むもの
/// - 後: [`tell_format`] の答えで、& の扱いの番号 @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
fn get_string_format_hotkey_prefix(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
    tell_format(ctx, "GdipGetStringFormatHotkeyPrefix", (format.0, out), |format| Ok(format.hotkey))
}

/// `GdipGetStringFormatLineAlign(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_format`] の拒むもの
/// - 後: [`tell_format`] の答えで、行の並ぶ向きの位置の番号 @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
fn get_string_format_line_align(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
    tell_format(ctx, "GdipGetStringFormatLineAlign", (format.0, out), |format| Ok(format.line_align))
}

/// `GdipGetStringFormatMeasurableCharacterRangeCount(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_format`] の拒むもの、数が 32 ビットに入らなければ `ManyPoints`
/// - 後: 並べ方が NULL なら InvalidParameter、他は [`tell_format`] の答えで、測る範囲の数 @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
fn get_string_format_measurable_character_range_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
fn get_string_format_tab_stop_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetStringFormatTabStopCount";
    tell_format(ctx, API, (format.0, out), |format| u32::try_from(format.stops.len()).map_err(|_| unsupported(API, GdiplusCase::ManyPoints)))
}

/// `GdipGetStringFormatTabStops(並べ方, 数, 始めの幅の出力先, 位置の出力先)`。
///
/// # 契約
/// - 拒む: [`held_format`] の拒むもの、数が負なら `NegativeStops`、kome の失敗なら `End`
/// - 後: どちらかの出力先が NULL なら InvalidParameter、他は始めの幅と、数を超えない前の方の位置を書いて Ok。持つ数より後には触れない。書けなければ access violation @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_string_format_tab_stops(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, count, first, stops): (GpFormat, DataLength, Va, Va)) -> Result<Reply, End> {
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
    Ok(ctx.or_raise(written).err().unwrap_or(Status::Ok.reply()))
}

/// `GdipGetStringFormatTrimming(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_format`] の拒むもの
/// - 後: [`tell_format`] の答えで、入りきらない文字の削り方の番号 @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Va)) -> Result<Reply, End>)]
fn get_string_format_trimming(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, out): (GpFormat, Va)) -> Result<Reply, End> {
    tell_format(ctx, "GdipGetStringFormatTrimming", (format.0, out), |format| Ok(format.trimming))
}

/// `GdipSetStringFormatAlign(並べ方, 番号)`。
///
/// # 契約
/// - 拒む: [`change_format`] の拒むもの
/// - 後: 番号が [`LAST_ALIGN`] より大きければ InvalidParameter で何も変えない。他は替えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, EnumNumber)) -> Result<Reply, End>)]
fn set_string_format_align(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, value): (GpFormat, EnumNumber)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, LocaleNumber, EnumNumber)) -> Result<Reply, End>)]
fn set_string_format_digit_substitution(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, language, substitute): (GpFormat, LocaleNumber, EnumNumber)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Flags)) -> Result<Reply, End>)]
fn set_string_format_flags(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, value): (GpFormat, Flags)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, EnumNumber)) -> Result<Reply, End>)]
fn set_string_format_hotkey_prefix(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, value): (GpFormat, EnumNumber)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, EnumNumber)) -> Result<Reply, End>)]
fn set_string_format_line_align(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, value): (GpFormat, EnumNumber)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, DataLength, Va)) -> Result<Reply, End>)]
fn set_string_format_measurable_character_ranges(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, count, ranges): (GpFormat, DataLength, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, Real, DataLength, Va)) -> Result<Reply, End>)]
fn set_string_format_tab_stops(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, first, count, stops): (GpFormat, Real, DataLength, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat, EnumNumber)) -> Result<Reply, End>)]
fn set_string_format_trimming(ctx: &mut Ctx<'_, '_, Gdiplus>, (format, value): (GpFormat, EnumNumber)) -> Result<Reply, End> {
    match numbered(value.0, LAST_TRIMMING) {
        Ok(value) => change_format(ctx, "GdipSetStringFormatTrimming", format.0, |format| {
            format.trimming = value;
            Ok(())
        }),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipStringFormatGetGenericDefault(出力先)`。
///
/// # 契約
/// - 拒む: [`give_generic`] の拒むもの
/// - 後: [`give_generic`] の答えで、既定の共有の並べ方 @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
fn string_format_get_generic_default(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    give_generic(ctx, "GdipStringFormatGetGenericDefault", Generic::Default, out)
}

/// `GdipStringFormatGetGenericTypographic(出力先)`。
///
/// # 契約
/// - 拒む: [`give_generic`] の拒むもの
/// - 後: [`give_generic`] の答えで、活字の共有の並べ方 @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
fn string_format_get_generic_typographic(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    give_generic(ctx, "GdipStringFormatGetGenericTypographic", Generic::Typographic, out)
}
