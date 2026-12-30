//! `GdipGetImageDecoders(Size)` と `GdipGetImageEncoders(Size)` の表。処理は [`sake_gdiplus_core::codecs::calls`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::codecs::calls;

use crate::Gdiplus;

/// 形式の一覧の関数が借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    calls::State { running: gdiplus.running != 0, guest: Guest::new(env, process) }
}

/// 形式の一覧の関数。
pub static APIS: [Api; 4] = [
    api!(Gdiplus, "GdipGetImageDecodersSize", narrow pure(view) calls::get_image_decoders_size),
    api!(Gdiplus, "GdipGetImageDecoders", narrow pure(view) calls::get_image_decoders),
    api!(Gdiplus, "GdipGetImageEncodersSize", narrow pure(view) calls::get_image_encoders_size),
    api!(Gdiplus, "GdipGetImageEncoders", narrow pure(view) calls::get_image_encoders),
];
