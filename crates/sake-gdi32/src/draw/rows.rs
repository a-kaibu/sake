//! 行ごとの画素 ([`Rows`]) を面へ書く ([`blt::replace`])。

use super::{Area, Pixels, stopped};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::Gdi;
use sake_gdi32_core::blt;
use sake_gdi32_core::rows::Rows;

/// 転送先の面の中の空でない矩形 `area` を `rows` の画素で置き換え、写した画素の数をホストへ知らせる。
pub(super) fn replace(ctx: &mut Ctx<'_, '_, Gdi>, pixels: &Pixels, area: Area, rows: &Rows<'_>) -> Result<(), End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    let painted = blt::replace(gdi, &mut sake::win::step::Guest::new(env, process), pixels, area, rows).map_err(|halt| stopped("GDI の描画", halt))?;
    ctx.env().drew(painted);
    Ok(())
}
