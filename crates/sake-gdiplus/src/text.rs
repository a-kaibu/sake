//! GDI+ の文章の関数 ([`sake_gdiplus_core::text`])。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_gdiplus_core::text::calls::{self, State};

use crate::Gdiplus;
use crate::paint::{Lent, lent};

/// 文章の関数が借りる状態。
fn lettering<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> State<'a> {
    let Lent { image, tables, system_hint, gdi, user: _ } = lent(ctx);
    let paint = sake_gdiplus_core::paint::State { image, brushes: tables.brushes, pens: tables.pens, attributes: tables.attributes, paths: tables.paths, regions: tables.regions, gdi };
    State { paint, fonts: tables.fonts, formats: tables.formats, families: tables.families, system_hint }
}

/// 文章の関数。
pub static APIS: [Api; 3] = [
    api!(Gdiplus, "GdipMeasureString", narrow pure(lettering) calls::measure_string),
    api!(Gdiplus, "GdipMeasureCharacterRanges", narrow pure(lettering) calls::measure_character_ranges),
    api!(Gdiplus, "GdipDrawString", narrow step(lettering) calls::DrawString),
];
