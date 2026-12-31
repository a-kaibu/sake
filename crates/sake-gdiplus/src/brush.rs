//! GDI+ の塗りの筆 (GpBrush) の 10 個の関数。
//!
//! Windows は筆の種類を確かめず、一色の筆にも網かけの関数が (逆も) 答える。その値も実機 (guest/gdipbrush.golden) で測り、
//! 筆の欄 ([`Brush`]) として持つ。グラデーションの筆 ([`line`]・[`path_gradient`]) と絵の筆 ([`texture`]) との取り違えは、筆の外を読み書きするので止める。どの関数も最後のエラーを変えない。

pub(super) mod line;
pub(super) mod path_gradient;
pub(super) mod texture;

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::brush::calls::{self, sharing};

use crate::Gdiplus;


pub(crate) use sake_gdiplus_rules::brush::Brush;

/// 筆の関数が借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, brushes, matrices, paths) = gdiplus.objects.brush_shelf();
    calls::State { running, made, brushes, matrices, paths, guest: Guest::new(env, process) }
}

/// 絵と画素を分け合う筆の関数が借りる状態。
fn sharing_view<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> sharing::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, brushes, images, attributes) = gdiplus.objects.sharing_shelf();
    sharing::State { running, made, brushes, images, attributes, sheets: &mut gdiplus.sheets, pixels: &mut gdiplus.pixels, guest: Guest::new(env, process) }
}

/// 筆の関数。
pub static APIS: [Api; 10] = [
    api!(Gdiplus, "GdipCloneBrush", narrow pure(sharing_view) calls::sharing::clone_brush),
    api!(Gdiplus, "GdipCreateHatchBrush", narrow pure(view) calls::solid::create_hatch_brush),
    api!(Gdiplus, "GdipCreateSolidFill", narrow pure(view) calls::solid::create_solid_fill),
    api!(Gdiplus, "GdipDeleteBrush", narrow step(sharing_view) calls::sharing::Delete),
    api!(Gdiplus, "GdipGetBrushType", narrow pure(view) calls::solid::get_brush_type),
    api!(Gdiplus, "GdipGetHatchBackgroundColor", narrow pure(view) calls::solid::get_hatch_background_color),
    api!(Gdiplus, "GdipGetHatchForegroundColor", narrow pure(view) calls::solid::get_hatch_foreground_color),
    api!(Gdiplus, "GdipGetHatchStyle", narrow pure(view) calls::solid::get_hatch_style),
    api!(Gdiplus, "GdipGetSolidFillColor", narrow pure(view) calls::solid::get_solid_fill_color),
    api!(Gdiplus, "GdipSetSolidFillColor", narrow pure(view) calls::solid::set_solid_fill_color),
];
