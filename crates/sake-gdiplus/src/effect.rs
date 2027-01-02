//! GDI+ の画像の効果の 6 個の関数。
//!
//! 処理は [`sake_gdiplus_core::effect`] にある。ここは表の行と、実行の文脈から状態を借りる関数だけを持つ。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::effect::{apply, calls};
use sake_gdiplus_core::image::calls::State;

use crate::Gdiplus;

/// 効果の関数が借りる状態。
fn effects<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, effects) = gdiplus.objects.effect_shelf();
    calls::State { running, made, effects, guest: Guest::new(env, process) }
}

/// 効果を掛ける関数が借りる状態。
fn applying<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> apply::Applying<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, images, graphics, effects) = gdiplus.objects.applying_shelf();
    let image = State { running, pixels: &mut gdiplus.pixels, made, images, graphics, sheets: &mut gdiplus.sheets, guest: Guest::new(env, process) };
    apply::Applying { image, effects }
}

/// 画像の効果の関数。
pub static APIS: [Api; 6] = [
    api!(Gdiplus, "GdipBitmapApplyEffect", step(applying) apply::BitmapApplyEffect),
    api!(Gdiplus, "GdipCreateEffect", pure(effects) calls::create_effect),
    api!(Gdiplus, "GdipDeleteEffect", pure(effects) calls::delete_effect),
    api!(Gdiplus, "GdipGetEffectParameterSize", pure(effects) calls::get_effect_parameter_size),
    api!(Gdiplus, "GdipGetEffectParameters", pure(effects) calls::get_effect_parameters),
    api!(Gdiplus, "GdipSetEffectParameters", pure(effects) calls::set_effect_parameters),
];
