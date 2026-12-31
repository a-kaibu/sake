//! 転送を他の DLL と同じ crate の旧い形の関数が呼ぶ入り口。処理は [`sake_gdi32_core::drawing`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{Coord, Extent, Hdc, Number, RasterOp};
use sake::win::ctx::Ctx;
use sake_winapi::step::Answer;
use sake_gdi32_core::drawing::dib::{self, Blitting};
use sake_gdi32_core::drawing::transfer;

use super::stopped;
use crate::Gdi;

/// 画素を写す関数の借りるもの。
pub(crate) fn blitting<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Blitting<'a> {
    blitting_of(ctx.again())
}

/// 上の DLL の作った文脈 `ctx` から、画素を写す関数の借りるもの。
#[must_use]
pub fn blitting_of<'a>(ctx: Ctx<'a, '_, Gdi>) -> Blitting<'a> {
    let (process, bits) = (ctx.core().process, crate::mapping::bits(&ctx));
    let (gdi, _, _, env) = ctx.into_layers();
    Blitting { table: gdi, memory: env, process, bits }
}

/// gdi32 の `StretchDIBits` ([`dib::stretch_di_bits`])。
///
/// # 契約
/// - 拒む: [`dib::stretch_di_bits`] の拒むもの
/// - 後: [`dib::stretch_di_bits`] の答え @test(sake::guests gdistretch::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, Va, Va, Number, RasterOp)) -> Result<Reply, End>)]
pub fn stretch_di_bits(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, Va, Va, Number, RasterOp)) -> Result<Reply, End> {
    let answer = dib::stretch_di_bits(blitting(ctx), args).map_err(|halt| stopped("StretchDIBits", halt))?;
    replied(ctx, answer)
}

/// 純粋な関数の答えを呼んだプログラムへ返す形にする。
pub(super) fn replied(ctx: &mut Ctx<'_, '_, Gdi>, answer: Answer) -> Result<Reply, End> {
    match answer.error {
        Some(error) => ctx.fail(error, answer.value),
        None => Ok(Reply::Return(answer.value)),
    }
}

/// gdi32 の `BitBlt` ([`transfer::bit_blt`])。
///
/// # 契約
/// - 拒む: [`transfer::bit_blt`] の拒むもの
/// - 後: [`transfer::bit_blt`] の答え @test(sake::guests bmpmake::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, RasterOp)) -> Result<Reply, End>)]
pub(crate) fn bit_blt(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, RasterOp)) -> Result<Reply, End> {
    let answer = transfer::bit_blt(blitting(ctx), args).map_err(|halt| stopped("BitBlt", halt))?;
    replied(ctx, answer)
}
