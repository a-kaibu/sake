//! 資源 (ID3D11Buffer・ID3D11Texture1D・ID3D11Texture2D・ID3D11Texture3D) の状態と、説明を尋ねる方法。

use super::Kind as Child;
use sake::end::End;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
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
