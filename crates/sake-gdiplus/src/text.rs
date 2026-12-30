//! GDI+ の文章の関数 ([`sake_gdiplus_core::text`])。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_gdiplus_core::text::calls::{self, State};

use crate::Gdiplus;

/// 文章の関数が借りる状態。
fn lettering<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> State<'a> {
    let process = ctx.process();
    let (gdiplus, under, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let tables = gdiplus.objects.text_shelf();
    let image = sake_gdiplus_core::image::calls::State { running, pixels: &mut gdiplus.pixels, made: tables.made, graphics: tables.graphics, images: tables.images, sheets: &mut gdiplus.sheets, guest: sake_winapi::guest::Guest::new(env, process) };
    let paint = sake_gdiplus_core::paint::State { image, brushes: tables.brushes, pens: tables.pens, attributes: tables.attributes, gdi: &mut under.gdi };
    State { paint, fonts: tables.fonts, formats: tables.formats, families: tables.families, system_hint: &mut gdiplus.system_hint, regions: tables.regions }
}

/// 文章の関数。
pub static APIS: [Api; 3] = [
    api!(Gdiplus, "GdipMeasureString", narrow pure(lettering) calls::measure_string),
    api!(Gdiplus, "GdipMeasureCharacterRanges", narrow pure(lettering) calls::measure_character_ranges),
    api!(Gdiplus, "GdipDrawString", narrow step(lettering) calls::DrawString),
];
