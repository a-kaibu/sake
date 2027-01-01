//! GDI+ のフォント (GpFont) の表の行と、状態の貸し出し。処理は [`sake_gdiplus_core::font::typeface`]。族と集まりの関数は [`collection`]。

pub(super) mod add;
pub(super) mod collection;
pub(super) mod family;

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::font::typeface::{calls, logfont};

pub(crate) use sake_gdiplus_core::font::typeface::Font;

use crate::Gdiplus;

/// フォントの関数の借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, under, core, env) = ctx.layers();
    let (tables, fonts, graphics) = gdiplus.objects.typeface_shelf(core.code_page);
    calls::State { running: gdiplus.running != 0, tables, fonts, graphics, dcs: &under.gdi, guest: Guest::new(env, process) }
}

/// フォントの関数。
pub static APIS: [Api; 14] = [
    api!(Gdiplus, "GdipCloneFont", narrow pure(view) calls::clone_font),
    api!(Gdiplus, "GdipCreateFont", narrow pure(view) calls::create_font),
    api!(Gdiplus, "GdipCreateFontFromDC", narrow pure(view) logfont::create_font_from_dc),
    api!(Gdiplus, "GdipCreateFontFromLogfontA", narrow pure(view) logfont::create_font_narrow),
    api!(Gdiplus, "GdipCreateFontFromLogfontW", narrow pure(view) logfont::create_font_wide),
    api!(Gdiplus, "GdipDeleteFont", narrow pure(view) calls::delete_font),
    api!(Gdiplus, "GdipGetFamily", narrow pure(view) calls::get_family),
    api!(Gdiplus, "GdipGetFontHeight", narrow pure(view) calls::get_font_height),
    api!(Gdiplus, "GdipGetFontHeightGivenDPI", narrow pure(view) calls::get_font_height_given_dpi),
    api!(Gdiplus, "GdipGetFontSize", narrow pure(view) calls::get_font_size),
    api!(Gdiplus, "GdipGetFontStyle", narrow pure(view) calls::get_font_style),
    api!(Gdiplus, "GdipGetFontUnit", narrow pure(view) calls::get_font_unit),
    api!(Gdiplus, "GdipGetLogFontA", narrow pure(view) logfont::get_log_font_narrow),
    api!(Gdiplus, "GdipGetLogFontW", narrow pure(view) logfont::get_log_font_wide),
];
