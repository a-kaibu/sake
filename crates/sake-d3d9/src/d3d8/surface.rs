//! IDirect3DSurface8 と IDirect3DVolume8: 作ること、形、Lock。
//!
//! 実機 (guest/d3d8lock.golden): CreateImageSurface は並びの分かる形式をどれも SYSTEMMEM に作る。描く先は標本の数と Lock できることを
//! 一緒に頼めない。Lock できる深度の面は D3DFMT_D16_LOCKABLE だけ。

use sake::win::state;
use super::image::{Image, Place, Shape};
use super::D3d8;
use sake::end::End;
use sake::win::ctx::Ctx;

/// CPU が Lock できる、形 `shape` の面 (中身は 0)。
///
/// # 契約
/// - 拒む: [`Shape::bytes`] の拒むものか、尽きた資源なら `End`
/// - 後: ゲストのメモリに置いた面 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, Shape) -> Result<Image, End>)]
pub(super) fn guest_image(ctx: &mut Ctx<'_, '_, D3d8>, shape: Shape) -> Result<Image, End> {
    let base = ctx.surface_memory(shape.bytes().ok_or(state("面のバイト数"))?)?;
    Ok(Image::new(shape, Place::Guest(base)))
}
