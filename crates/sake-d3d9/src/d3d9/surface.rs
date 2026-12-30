//! IDirect3DSurface9 と、面を作る・写す装置の方法。

use sake::guest::Va;
use sake::win::args::{ComObject, Hdc};
use super::image::{lend_dc, return_dc};
use super::D3d9;
use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;

/// IDirect3DSurface9::GetDC。規則は [`lend_dc`]。
///
/// # 契約
/// - 拒む: [`lend_dc`] が拒めば `End`
/// - 後: [`lend_dc`] @test(sake::guests d3d9tex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_surface_dc(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    Ok(Reply::Return(lend_dc(ctx, "IDirect3DSurface9::GetDC", this.0, out.get())?))
}

/// IDirect3DSurface9::ReleaseDC。規則は [`return_dc`]。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: [`return_dc`] @test(sake::guests d3d9tex::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Hdc)) -> Result<Reply, End>)]
pub(super) fn release_surface_dc(ctx: &mut Ctx<'_, '_, D3d9>, (this, hdc): (ComObject, Hdc)) -> Result<Reply, End> {
    Ok(Reply::Return(return_dc(ctx, "IDirect3DSurface9::ReleaseDC", this.0, hdc.0)?))
}

