//! アルファの転送を、画面へ出す控え ([`crate::buffer`]) が呼ぶ入り口。処理は [`sake_gdi32_core::drawing`]。

use sake::end::End;
use sake::win::Reply;
use sake::win::args::{Blend, Coord, Extent, Hdc};
use sake::win::ctx::Ctx;
use sake_gdi32_core::drawing::blend;

use super::dib_blit::{blitting, replied};
use super::stopped;
use crate::Gdi;

pub use sake_gdi32_core::drawing::blend::over;

/// `api` の名前での [`blend::alpha_blend`]。
///
/// # 契約
/// - 拒む: [`blend::alpha_blend`] の拒むもの
/// - 後: [`blend::alpha_blend`] の答え @test(sake::guests msimg::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Blend)) -> Result<Reply, End>)]
pub(crate) fn alpha_blend(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, args: (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, Blend)) -> Result<Reply, End> {
    let answer = blend::alpha_blend(blitting(ctx), args).map_err(|halt| stopped(api, halt))?;
    replied(ctx, answer)
}
