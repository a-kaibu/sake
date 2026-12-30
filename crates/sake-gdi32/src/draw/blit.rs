//! 同じ crate の旧い形の関数が画素を写す口。画面の間の転送は [`sake_gdi32_core::drawing::transfer`]。
use sake_gdi32_core::blt::{self, Source};
use super::*;
use sake::win::ctx::Ctx;
use crate::Gdi;

/// 転送元の画素を ROP で転送先の clip と重なる矩形へ写し ([`blt::blit`])、写した画素の数をホストへ知らせる。
pub(super) fn blit(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, source: Source<'_>, raster: (u8, &Pattern)) -> Result<(), End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    let copied = blt::blit(gdi, &mut sake::win::step::Guest::new(env, process), target, area, source, raster).map_err(|halt| stopped(api, halt))?;
    ctx.env().drew(copied);
    Ok(())
}
