//! GDI+ の文字の並べ方 (GpStringFormat) の 22 個の関数。
//!
//! 値の規則は [`rules`] にある。Windows は NULL の並べ方を確かめない関数で NULL を読み書きして落ちるので、[`GdiplusCase::NullFormat`] で止める。
//! どの関数も最後のエラーを変えない (guest/gdipfmt.golden)。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, EnumNumber, Flags, GpFormat, LocaleNumber};
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake::win::env::abi;
use crate::Gdiplus;
use crate::objects;
use sake_vector::real::Real;
use crate::status::{Answer, Status};

use sake_gdiplus_rules::format::{Digits, LAST_ALIGN, LAST_HOTKEY, LAST_TRIMMING, MOST_RANGES, numbered};

mod getters;
mod setters;

use getters::{get_string_format_align, get_string_format_digit_substitution, get_string_format_flags, get_string_format_hotkey_prefix, get_string_format_line_align, get_string_format_measurable_character_range_count, get_string_format_tab_stop_count, get_string_format_tab_stops, get_string_format_trimming};
use setters::{set_string_format_align, set_string_format_digit_substitution, set_string_format_flags, set_string_format_hotkey_prefix, set_string_format_line_align, set_string_format_measurable_character_ranges, set_string_format_tab_stops, set_string_format_trimming};
pub(crate) use sake_gdiplus_rules::format::{Format, Generic};

/// 文字の並べ方の関数。
pub static APIS: [Api; 22] = [
    api!(Gdiplus, "GdipCloneStringFormat", clone_string_format),
    api!(Gdiplus, "GdipCreateStringFormat", create_string_format),
    api!(Gdiplus, "GdipDeleteStringFormat", delete_string_format),
    api!(Gdiplus, "GdipGetStringFormatAlign", get_string_format_align),
    api!(Gdiplus, "GdipGetStringFormatDigitSubstitution", get_string_format_digit_substitution),
    api!(Gdiplus, "GdipGetStringFormatFlags", get_string_format_flags),
    api!(Gdiplus, "GdipGetStringFormatHotkeyPrefix", get_string_format_hotkey_prefix),
    api!(Gdiplus, "GdipGetStringFormatLineAlign", get_string_format_line_align),
    api!(Gdiplus, "GdipGetStringFormatMeasurableCharacterRangeCount", get_string_format_measurable_character_range_count),
    api!(Gdiplus, "GdipGetStringFormatTabStopCount", get_string_format_tab_stop_count),
    api!(Gdiplus, "GdipGetStringFormatTabStops", get_string_format_tab_stops),
    api!(Gdiplus, "GdipGetStringFormatTrimming", get_string_format_trimming),
    api!(Gdiplus, "GdipSetStringFormatAlign", set_string_format_align),
    api!(Gdiplus, "GdipSetStringFormatDigitSubstitution", set_string_format_digit_substitution),
    api!(Gdiplus, "GdipSetStringFormatFlags", set_string_format_flags),
    api!(Gdiplus, "GdipSetStringFormatHotkeyPrefix", set_string_format_hotkey_prefix),
    api!(Gdiplus, "GdipSetStringFormatLineAlign", set_string_format_line_align),
    api!(Gdiplus, "GdipSetStringFormatMeasurableCharacterRanges", set_string_format_measurable_character_ranges),
    api!(Gdiplus, "GdipSetStringFormatTabStops", set_string_format_tab_stops),
    api!(Gdiplus, "GdipSetStringFormatTrimming", set_string_format_trimming),
    api!(Gdiplus, "GdipStringFormatGetGenericDefault", string_format_get_generic_default),
    api!(Gdiplus, "GdipStringFormatGetGenericTypographic", string_format_get_generic_typographic),
];

/// ポインタ `handle` の並べ方。
///
/// # 契約
/// - 拒む: NULL なら `NullFormat`、[`objects::held_object`] の拒むもの
/// - 後: その並べ方の写し @test(sake::guests gdipfmt::the_default_host_matches_windows)
fn held_format(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Format, End> {
    objects::held_object::<Format>(ctx, api, handle)?.map_err(|_| unsupported(api, GdiplusCase::NullFormat))
}

/// ポインタ `handle` の並べ方を `change` で変える。
///
/// # 契約
/// - 拒む: NULL なら `NullFormat`、[`objects::held_mut`] の拒むもの
/// - 後: `change` が拒めばその状態、他は変えて Ok @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn<F>(&mut Ctx<Gdiplus>, &str, u32, F) -> Result<Reply, End>)]
fn change_format<F: FnOnce(&mut Format) -> Result<(), Status>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, change: F) -> Result<Reply, End> {
    match objects::held_mut::<Format>(ctx, api, handle)? {
        Ok(format) => Ok(match change(format) {
            Ok(()) => Status::Ok,
            Err(status) => status,
        }
        .reply()),
        Err(_) => Err(unsupported(api, GdiplusCase::NullFormat)),
    }
}

/// 並べ方についての 32 ビットの答え `ask` を `out` へ書く。
///
/// # 契約
/// - 拒む: 出力先があって並べ方が NULL なら `NullFormat`、[`objects::tell`] の拒むもの
/// - 後: 出力先が NULL なら InvalidParameter、他は答えを書いて Ok。書けなければ access violation @test(sake::guests gdipfmt::the_default_host_matches_windows)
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
    Ok(Reply::after(ctx.write_or_raise(out, &handle.to_le_bytes())?, Status::Ok.reply()))
}

/// ゲストの渡した並びの数 `count` (INT)。
///
/// # 契約
/// - 後: 負の数は 0、他はその数 @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub(crate) fn counted(count: i32) -> usize {
    host_len(count.max(0).cast_unsigned())
}

/// `GdipCloneStringFormat(並べ方, 出力先)`。
///
/// # 契約
/// - 拒む: [`held_format`] と [`objects::give_object`] の拒むもの
/// - 後: 出力先が NULL なら InvalidParameter、他は同じ値の新しい並べ方のポインタを書いて Ok。共有の並べ方の写しは共有でない @test(sake::guests gdipfmt::the_default_host_matches_windows)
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFormat,)) -> Result<Reply, End>)]
fn delete_string_format(ctx: &mut Ctx<'_, '_, Gdiplus>, (format,): (GpFormat,)) -> Result<Reply, End> {
    const API: &str = "GdipDeleteStringFormat";
    if objects::is_generic(ctx, format.0) {
        return Ok(Status::Ok.reply());
    }
    objects::discard_object::<Format>(ctx, API, format.0)
}

/// `GdipStringFormatGetGenericDefault(出力先)`。
///
/// # 契約
/// - 拒む: [`give_generic`] の拒むもの
/// - 後: [`give_generic`] の答えで、既定の共有の並べ方 @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
fn string_format_get_generic_default(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    give_generic(ctx, "GdipStringFormatGetGenericDefault", Generic::Default, out)
}

/// `GdipStringFormatGetGenericTypographic(出力先)`。
///
/// # 契約
/// - 拒む: [`give_generic`] の拒むもの
/// - 後: [`give_generic`] の答えで、活字の共有の並べ方 @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
fn string_format_get_generic_typographic(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    give_generic(ctx, "GdipStringFormatGetGenericTypographic", Generic::Typographic, out)
}
