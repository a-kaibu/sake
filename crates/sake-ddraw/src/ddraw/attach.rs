//! 面を面に付けること: 五つの版の AddAttachedSurface・DeleteAttachedSurface・GetAttachedSurface・EnumAttachedSurfaces (実機: guest/ddattach.golden)。
//!
//! 同じ種類の面 (どちらもテクスチャか、どちらもテクスチャでなく、深度も同じ) を付けると、二つの面は輪になる: 付けられた面も、付けた面を付いている面として返す。
//! 輪の最後のつなぎ ([`Link::counted`] が偽) だけは参照を持たない。

#[cfg(kani)]
mod proofs;
use sake::end::End;
use sake::win::kernel32::vm::ended;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, Param};
use sake::win::ctx::Ctx;
use super::api::*;
use super::refs::surface_version;
use super::search::{Walk, call_surface};
use super::Ddraw;

/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 呼び返しが NULL なら E_INVALIDARG。[`attachments`] の面を順に、呼んだ版の [`super::faces::SurfaceVersion::attached`] の番地に参照を一つ足して呼び返す @test(sake::guests ddsurfq::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Param, Va)) -> Result<Reply, End>)]
pub(super) fn enum_attached_surfaces(ctx: &mut Ctx<'_, '_, Ddraw>, (this, context, target): (ComObject, Param, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawSurface7::EnumAttachedSurfaces";
    let version = surface_version(ctx.dll(), API, this.0)?.attached();
    if target.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let attached = ctx.dll().table.attachments(this.0).map_err(|halt| ended(API, halt))?;
    let walk = Walk::new(ctx.dll(), target.get(), context.0, version, &attached)?;
    call_surface(ctx, walk)
}
