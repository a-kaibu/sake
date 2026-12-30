//! アルファとキーの転送とグラデーションを msimg32 が呼ぶ入り口。処理は [`sake_gdi32_core::drawing`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{Blend, Color, Coord, DataLength, Extent, Hdc, Number};
use sake::win::ctx::Ctx;
use sake_gdi32_core::drawing::{blend, gradient};
use sake_winapi::step::Halt;

use super::dib_blit::{blitting, replied};
use super::stopped;
use crate::Gdi;

pub use sake_gdi32_core::drawing::blend::over;

/// 答えか止まった訳を、`api` の呼び出しへ返す形にする。
fn answered(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, answer: Result<sake_winapi::step::Answer, Halt>) -> Result<Reply, End> {
    let answer = answer.map_err(|halt| stopped(api, halt))?;
    replied(ctx, answer)
}

/// msimg32 の `AlphaBlend` ([`blend::alpha_blend`])。
///
/// # 契約
/// - 拒む: [`blend::alpha_blend`] の拒むもの
/// - 後: [`blend::alpha_blend`] の答え @test(sake::guests msimg::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Blend)) -> Result<Reply, End>)]
pub fn alpha_blend(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, args: (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Blend)) -> Result<Reply, End> {
    let answer = blend::alpha_blend(blitting(ctx), args);
    answered(ctx, api, answer)
}

/// msimg32 の `TransparentBlt` ([`blend::transparent_blt`])。
///
/// # 契約
/// - 拒む: [`blend::transparent_blt`] の拒むもの
/// - 後: [`blend::transparent_blt`] の答え @test(sake::guests msimg::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Color)) -> Result<Reply, End>)]
pub fn transparent_blt(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, args: (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Color)) -> Result<Reply, End> {
    let answer = blend::transparent_blt(blitting(ctx), args);
    answered(ctx, api, answer)
}

/// msimg32 の `GradientFill` ([`gradient::gradient_fill`])。
///
/// # 契約
/// - 拒む: [`gradient::gradient_fill`] の拒むもの
/// - 後: [`gradient::gradient_fill`] の答え @test(sake::guests msimg::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Hdc, Va, DataLength, Va, DataLength, Number)) -> Result<Reply, End>)]
pub fn fill_gradient(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, args: (Hdc, Va, DataLength, Va, DataLength, Number)) -> Result<Reply, End> {
    let answer = gradient::gradient_fill(blitting(ctx), args);
    answered(ctx, api, answer)
}
