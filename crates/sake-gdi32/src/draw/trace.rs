//! 描ける面を借りて、描画の core ([`sake_gdi32_core::stroke`]) を呼ぶ。
use sake_gdi32_core::stroke::{self, Board};
use sake_gdi32_core::dash::Phase;
use sake_raster::gdi::figure::Figure;

pub(super) use sake_gdi32_core::stroke::{PenDraw, Tracer};

use super::*;
use sake::win::ctx::Ctx;
use crate::Gdi;

/// 描ける面 `canvas` の表とメモリを借りて `draw` を呼ぶ。
pub(super) fn drawing<T>(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas, draw: impl FnOnce(&mut Board<'_, '_>) -> Result<T, Halt>) -> Result<T, End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    let guest = &mut sake::win::step::Guest::new(env, process);
    draw(&mut Board { canvas: gdi, guest, dc: canvas.dc(), target: canvas.target() }).map_err(|halt| stopped(api, halt))
}

/// DC のペンを描画に使う ([`stroke::pen_draw`])。
pub(super) fn pen_draw(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas) -> Result<PenDraw, End> {
    stroke::pen_draw(ctx.dll_mut(), canvas.dc(), canvas.target()).map_err(|halt| stopped(api, halt))
}

/// 図形の輪郭をなぞるペン ([`stroke::pen_frame`])。
pub(super) fn pen_frame(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas) -> Result<Option<Tracer>, End> {
    stroke::pen_frame(ctx.dll_mut(), canvas.dc(), canvas.target()).map_err(|halt| stopped(api, halt))
}

/// 箱を持つ図形の輪郭をなぞるペン ([`stroke::shape_frame`])。
pub(super) fn shape_frame(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas) -> Result<Option<Tracer>, End> {
    stroke::shape_frame(ctx.dll_mut(), canvas.dc(), canvas.target()).map_err(|halt| stopped(api, halt))
}

/// 輪郭 `figures` を一つの描画としてなぞる。
pub(super) fn trace(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas, tracer: &Tracer, phase: Phase, figures: &[Figure]) -> Result<(), End> {
    drawing(ctx, api, canvas, |board| board.trace(tracer, phase, figures))
}

/// 図形の中をブラシで塗り、輪郭をなぞる。
pub(super) fn enclose(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, canvas: &Canvas, tracer: Option<&Tracer>, phase: Phase, figures: &[Figure], inside: &Rows) -> Result<(), End> {
    drawing(ctx, api, canvas, |board| board.enclose(tracer, phase, figures, inside))
}
