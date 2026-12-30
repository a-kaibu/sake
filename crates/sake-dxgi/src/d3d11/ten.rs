//! Direct3D 10 の資源の面: ID3D10Device1 の作成の方法と、ID3D10Buffer・ID3D10Texture1D・2D・3D の方法。
//! 説明の確かめ方は [`sake_d3d11_core::ten`]。D3D10 の資源は D3D11 の資源そのもので、面だけが違う。

use sake_num::{Absent, OrAbsent as _};
use sake::guest::Va;
use sake::win::args::{ComObject, Flags, Index, ValueType};
use sake_d3d11_core::resource::Shape;
use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use super::map::located;
use crate::dxgi::object::put_words;
use crate::dxgi::{Dxgi, E_INVALIDARG};

/// 資源 `this` の番 `sub` を写し、`out` へ、写せれば番地と歩幅の先頭 `count` 語を、写せなければ 0 を `count` 語書く。
///
/// # 契約
/// - 拒む: 資源でないか、DO_NOT_WAIT を付けた STAGING の写し、書けない出力先なら `End`
/// - 後: 写せれば S_OK、写せなければ E_INVALIDARG @test(sake::guests d3d10res::the_default_host_matches_windows) @test(sake::guests d3d10lim::the_default_host_matches_windows)
fn mapped(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, this: u32, (sub, kind, flags): (u32, u32, u32), out: Va) -> Result<Reply, End> {
    let found = ctx.dll().resource(api, this)?.1;
    let count = match found.shape {
        Shape::Buffer | Shape::Line => 1,
        Shape::Plane => 2,
        Shape::Volume => 3,
    };
    let words = located(api, found, (sub, kind, flags))?;
    put_words(ctx, api, out, words.absent_default(Absent::Declined).into_iter().take(count))?;
    Ok(Reply::Return(if words.is_some() { S_OK } else { E_INVALIDARG }))
}

/// ID3D10Buffer::Map。
///
/// # 契約
/// - 拒む: [`mapped`] の拒むもの
/// - 後: [`mapped`] の答え @test(sake::guests d3d10res::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ValueType, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn map_buffer10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, kind, flags, out): (ComObject, ValueType, Flags, Va)) -> Result<Reply, End> {
    mapped(ctx, "ID3D10Buffer::Map", this.0, (0, kind.0, flags.0), out)
}

/// ID3D10Texture1D::Map。
///
/// # 契約
/// - 拒む: [`mapped`] の拒むもの
/// - 後: [`mapped`] の答え @test(sake::guests d3d10res::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn map_line10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, sub, kind, flags, out): (ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End> {
    mapped(ctx, "ID3D10Texture1D::Map", this.0, (sub.0, kind.0, flags.0), out)
}

/// ID3D10Texture2D::Map。
///
/// # 契約
/// - 拒む: [`mapped`] の拒むもの
/// - 後: [`mapped`] の答え @test(sake::guests d3d10res::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn map_plane10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, sub, kind, flags, out): (ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End> {
    mapped(ctx, "ID3D10Texture2D::Map", this.0, (sub.0, kind.0, flags.0), out)
}

/// ID3D10Texture3D::Map。
///
/// # 契約
/// - 拒む: [`mapped`] の拒むもの
/// - 後: [`mapped`] の答え @test(sake::guests d3d10res::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn map_volume10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, sub, kind, flags, out): (ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End> {
    mapped(ctx, "ID3D10Texture3D::Map", this.0, (sub.0, kind.0, flags.0), out)
}

/// ID3D10Buffer::Unmap — 写していない資源でも何も起こさない。
///
/// # 契約
/// - 拒む: 資源でなければ `End`
/// - 後: 何も変えない @test(sake::guests d3d10res::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn unmap_buffer10(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().resource("ID3D10Buffer::Unmap", this.0)?;
    Ok(Reply::Return(0))
}

/// ID3D10Texture1D・2D・3D の Unmap — 写していない資源でも何も起こさない。
///
/// # 契約
/// - 拒む: 資源でなければ `End`
/// - 後: 何も変えない @test(sake::guests d3d10res::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn unmap_texture10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, _sub): (ComObject, Index)) -> Result<Reply, End> {
    ctx.dll().resource("ID3D10Texture::Unmap", this.0)?;
    Ok(Reply::Return(0))
}
