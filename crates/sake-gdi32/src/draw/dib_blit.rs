//! メモリの DIB からの転送の、他の DLL (msvfw32) が呼ぶ入り口。処理は [`sake_gdi32_core::drawing::dib`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{Coord, Extent, Hdc, Number, RasterOp};
use sake::win::ctx::Ctx;
use sake_gdi32_core::drawing::dib::{self, Blitting};

use super::stopped;
use crate::Gdi;

/// 画素を写す関数の借りるもの。
pub(crate) fn blitting<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Blitting<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Blitting { table: gdi, memory: env, process }
}

/// gdi32 の `StretchDIBits` ([`dib::stretch_di_bits`])。
///
/// # 契約
/// - 拒む: [`dib::stretch_di_bits`] の拒むもの
/// - 後: [`dib::stretch_di_bits`] の答え @test(sake::guests gdistretch::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, Va, Va, Number, RasterOp)) -> Result<Reply, End>)]
pub fn stretch_di_bits(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, Va, Va, Number, RasterOp)) -> Result<Reply, End> {
    let answer = dib::stretch_di_bits(blitting(ctx), args).map_err(|halt| stopped("StretchDIBits", halt))?;
    match answer.error {
        Some(error) => ctx.fail(error, answer.value),
        None => Ok(Reply::Return(answer.value)),
    }
}
