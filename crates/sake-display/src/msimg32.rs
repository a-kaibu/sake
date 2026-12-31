//! msimg32 の関数の表。
//!
//! AlphaBlend・TransparentBlt・GradientFill は、gdi32 の GdiAlphaBlend・GdiTransparentBlt・GdiGradientFill と同じ処理である
//! (Windows 実機 guest/msimg.golden は同じ引数の二つを並べて測った)。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_gdi32::Gdi;
use sake_gdi32_core::drawing::dib::Blitting;
use sake_gdi32_core::drawing::blend::{alpha_blend, transparent_blt};
use sake_gdi32_core::drawing::gradient::gradient_fill;
use sake_save::Save;

/// msimg32 の状態 (プロセスごと。`sake_windows::leaves` が持つ)。関数は全て gdi32 の状態を使うので、自分の物は無い。
#[derive(Debug, Default, Save)]
pub struct Msimg32;

sake::win::leaf::leaf!(Msimg32, Msimg32, over Gdi);

impl sake::win::ctx::SetsLastError for Msimg32 {}

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// 混ぜて写す関数。
static APIS: [Api; 3] = [
    api!(Msimg32, "AlphaBlend", pure(blitting) alpha_blend),
    api!(Msimg32, "GradientFill", pure(blitting) gradient_fill),
    api!(Msimg32, "TransparentBlt", pure(blitting) transparent_blt),
];

/// 混ぜて写す関数が借りる状態。
fn blitting<'a>(ctx: &'a mut Ctx<'_, '_, Msimg32>) -> Blitting<'a> {
    sake_gdi32::draw::blitting_of(ctx.on::<Gdi>())
}
