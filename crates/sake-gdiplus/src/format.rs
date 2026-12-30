//! GDI+ の文字の並べ方 (GpStringFormat) の 22 個の関数。
//!
//! 処理は [`sake_gdiplus_core::format::calls`] にある。ここは表の行と、実行の文脈から状態を借りる関数だけを持つ。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::format::calls;

use crate::Gdiplus;

pub(crate) use sake_gdiplus_rules::format::{Format, Generic};

/// 文字の並べ方の関数が借りる状態。
fn formats<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, formats, generics) = gdiplus.objects.format_shelf();
    calls::State { running, made, formats, generics, guest: Guest::new(env, process) }
}

/// 文字の並べ方の関数。
pub static APIS: [Api; 22] = [
    api!(Gdiplus, "GdipCloneStringFormat", narrow pure(formats) calls::clone_string_format),
    api!(Gdiplus, "GdipCreateStringFormat", narrow pure(formats) calls::create_string_format),
    api!(Gdiplus, "GdipDeleteStringFormat", narrow pure(formats) calls::delete_string_format),
    api!(Gdiplus, "GdipGetStringFormatAlign", narrow pure(formats) calls::get_string_format_align),
    api!(Gdiplus, "GdipGetStringFormatDigitSubstitution", narrow pure(formats) calls::get_string_format_digit_substitution),
    api!(Gdiplus, "GdipGetStringFormatFlags", narrow pure(formats) calls::get_string_format_flags),
    api!(Gdiplus, "GdipGetStringFormatHotkeyPrefix", narrow pure(formats) calls::get_string_format_hotkey_prefix),
    api!(Gdiplus, "GdipGetStringFormatLineAlign", narrow pure(formats) calls::get_string_format_line_align),
    api!(Gdiplus, "GdipGetStringFormatMeasurableCharacterRangeCount", narrow pure(formats) calls::get_string_format_measurable_character_range_count),
    api!(Gdiplus, "GdipGetStringFormatTabStopCount", narrow pure(formats) calls::get_string_format_tab_stop_count),
    api!(Gdiplus, "GdipGetStringFormatTabStops", narrow pure(formats) calls::get_string_format_tab_stops),
    api!(Gdiplus, "GdipGetStringFormatTrimming", narrow pure(formats) calls::get_string_format_trimming),
    api!(Gdiplus, "GdipSetStringFormatAlign", narrow pure(formats) calls::set_string_format_align),
    api!(Gdiplus, "GdipSetStringFormatDigitSubstitution", narrow pure(formats) calls::set_string_format_digit_substitution),
    api!(Gdiplus, "GdipSetStringFormatFlags", narrow pure(formats) calls::set_string_format_flags),
    api!(Gdiplus, "GdipSetStringFormatHotkeyPrefix", narrow pure(formats) calls::set_string_format_hotkey_prefix),
    api!(Gdiplus, "GdipSetStringFormatLineAlign", narrow pure(formats) calls::set_string_format_line_align),
    api!(Gdiplus, "GdipSetStringFormatMeasurableCharacterRanges", narrow pure(formats) calls::set_string_format_measurable_character_ranges),
    api!(Gdiplus, "GdipSetStringFormatTabStops", narrow pure(formats) calls::set_string_format_tab_stops),
    api!(Gdiplus, "GdipSetStringFormatTrimming", narrow pure(formats) calls::set_string_format_trimming),
    api!(Gdiplus, "GdipStringFormatGetGenericDefault", narrow pure(formats) calls::string_format_get_generic_default),
    api!(Gdiplus, "GdipStringFormatGetGenericTypographic", narrow pure(formats) calls::string_format_get_generic_typographic),
];
