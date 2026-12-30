//! 資源 (ID3D11Buffer・ID3D11Texture1D・ID3D11Texture2D・ID3D11Texture3D) の状態と、説明を尋ねる方法。

use sake::win::args::{ComObject, SingleBits};
use super::Kind as Child;
use sake_d3d11_core::resource::{MISC_CLAMP, level_floor};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::Kind;
use sake_d3d11_core::lives::Id;
use sake::win::state;

pub(crate) use sake_d3d11_core::object::parts::Resource;

impl Dxgi {
    /// 中身を持つ資源の番号。開いた共有の資源は元の資源。
    pub(crate) fn root(&self, id: Id) -> Result<Id, End> {
        Ok(match &self.object(id)?.kind {
            Kind::Child(Child::Opened(opened)) => opened.root(),
            Kind::Child(_) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::Device(_) | Kind::SwapChain(_) => id,
        })
    }

    /// 番号 `id` の資源。
    pub(crate) fn resource_of(&self, id: Id) -> Result<&Resource, End> {
        let Kind::Child(Child::Resource(resource)) = &self.object(self.root(id)?)?.kind else {
            return Err(state("資源でないオブジェクト"));
        };
        Ok(resource)
    }

    /// [`Dxgi::resource_of`] の書き換えられる形。
    pub(crate) fn resource_mut(&mut self, id: Id) -> Result<&mut Resource, End> {
        let root = self.root(id)?;
        let Kind::Child(Child::Resource(resource)) = &mut self.object_mut(root)?.kind else {
            return Err(state("資源でないオブジェクト"));
        };
        Ok(resource)
    }

    /// 面 `this` の資源の番号と状態。
    pub(crate) fn resource(&self, api: &'static str, this: u32) -> Result<(Id, &Resource), End> {
        let id = self.id(api, this)?;
        let Kind::Child(Child::Resource(resource)) = &self.object(self.root(id)?)?.kind else {
            return Err(unsupported(api, D3d11Case::NotResource));
        };
        Ok((id, resource))
    }
}

/// ID3D11DeviceContext::SetResourceMinLOD。
///
/// # 契約
/// - 拒む: 文脈と資源でなければ `End`
/// - 後: 下限を持てる旗 (D3D11_RESOURCE_MISC_RESOURCE_CLAMP) のある資源の下限は渡した値。旗が無いか、正の無限大か非数なら前のまま @test(sake::guests d3d11tags::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, SingleBits)) -> Result<Reply, End>)]
pub(super) fn set_resource_min_lod(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource, floor): (ComObject, ComObject, SingleBits)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::SetResourceMinLOD";
    ctx.dll().context(API, this.0)?;
    let id = ctx.dll().resource(API, resource.0)?.0;
    let resource = ctx.dll_mut().resource_mut(id)?;
    if resource.misc & MISC_CLAMP != 0
        && let Some(floor) = level_floor(floor.0)
    {
        resource.floor = floor;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::GetResourceMinLOD。
///
/// # 契約
/// - 拒む: 文脈と資源でなければ `End`
/// - 後: 最後に受けた下限 (初めは 0) を単精度で返す @test(sake::guests d3d11tags::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn get_resource_min_lod(ctx: &mut Ctx<'_, '_, Dxgi>, (this, resource): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::GetResourceMinLOD";
    ctx.dll().context(API, this.0)?;
    Ok(Reply::ReturnSingle(ctx.dll().resource(API, resource.0)?.1.floor))
}
