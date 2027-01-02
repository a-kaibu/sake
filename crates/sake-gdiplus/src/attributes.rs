//! `GpImageAttributes` の 6 個の関数の表。処理は [`sake_gdiplus_core::attributes::calls`] にある。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::attributes::calls;

use crate::Gdiplus;

pub(crate) use sake_gdiplus_rules::attributes::Attributes;

/// `ImageAttributes` の関数が借りる状態。
fn attributes<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, attributes) = gdiplus.objects.attributes_shelf();
    calls::State { running, made, attributes, guest: Guest::new(env, process) }
}

/// `ImageAttributes` の関数。
pub static APIS: [Api; 6] = [
    api!(Gdiplus, "GdipCreateImageAttributes", pure(attributes) calls::create_image_attributes),
    api!(Gdiplus, "GdipCloneImageAttributes", pure(attributes) calls::clone_image_attributes),
    api!(Gdiplus, "GdipDisposeImageAttributes", pure(attributes) calls::dispose_image_attributes),
    api!(Gdiplus, "GdipSetImageAttributesColorMatrix", pure(attributes) calls::set_image_attributes_color_matrix),
    api!(Gdiplus, "GdipSetImageAttributesColorKeys", pure(attributes) calls::set_image_attributes_color_keys),
    api!(Gdiplus, "GdipSetImageAttributesWrapMode", pure(attributes) calls::set_image_attributes_wrap_mode),
];
