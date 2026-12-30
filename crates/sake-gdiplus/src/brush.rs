//! GDI+ の塗りの筆 (GpBrush) の 10 個の関数。
//!
//! Windows は筆の種類を確かめず、一色の筆にも網かけの関数が (逆も) 答える。その値も実機 (guest/gdipbrush.golden) で測り、
//! 筆の欄 ([`Brush`]) として持つ。グラデーションの筆 ([`line`]・[`path_gradient`]) と絵の筆 ([`texture`]) との取り違えは、筆の外を読み書きするので止める。どの関数も最後のエラーを変えない。

pub(super) mod line;
pub(super) mod path_gradient;
pub(super) mod texture;
mod shared;

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::brush::calls;

use crate::Gdiplus;

use shared::{clone_brush, delete_brush};

pub(crate) use sake_gdiplus_rules::brush::{Brush, Hatch};

/// 筆の関数が借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, brushes, matrices, paths) = gdiplus.objects.brush_shelf();
    calls::State { running, made, brushes, matrices, paths, guest: Guest::new(env, process) }
}

/// 筆の関数。
pub static APIS: [Api; 10] = [
    api!(Gdiplus, "GdipCloneBrush", clone_brush),
    api!(Gdiplus, "GdipCreateHatchBrush", narrow pure(view) calls::solid::create_hatch_brush),
    api!(Gdiplus, "GdipCreateSolidFill", narrow pure(view) calls::solid::create_solid_fill),
    api!(Gdiplus, "GdipDeleteBrush", delete_brush),
    api!(Gdiplus, "GdipGetBrushType", narrow pure(view) calls::solid::get_brush_type),
    api!(Gdiplus, "GdipGetHatchBackgroundColor", narrow pure(view) calls::solid::get_hatch_background_color),
    api!(Gdiplus, "GdipGetHatchForegroundColor", narrow pure(view) calls::solid::get_hatch_foreground_color),
    api!(Gdiplus, "GdipGetHatchStyle", narrow pure(view) calls::solid::get_hatch_style),
    api!(Gdiplus, "GdipGetSolidFillColor", narrow pure(view) calls::solid::get_solid_fill_color),
    api!(Gdiplus, "GdipSetSolidFillColor", narrow pure(view) calls::solid::set_solid_fill_color),
];
