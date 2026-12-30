//! 資源の見え方 (ID3D11ShaderResourceView・RenderTargetView・DepthStencilView・UnorderedAccessView) の引き当て。

use super::Kind as Child;
use sake_d3d11_core::view::Role;
use sake::end::End;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake_d3d11_core::lives::Id;
use crate::dxgi::Dxgi;
use crate::dxgi::object::Kind;

pub(crate) use sake_d3d11_core::object::parts::View;

impl Dxgi {
    /// 番号 `id` の見え方。
    pub(super) fn view_of(&self, id: Id) -> Option<&View> {
        let Kind::Child(Child::View(view)) = &self.object(id).ok()?.kind else {
            return None;
        };
        Some(view)
    }

    /// [`Dxgi::view_of`] の書き換えられる形。
    pub(super) fn view_mut(&mut self, id: Id) -> Result<&mut View, End> {
        let Kind::Child(Child::View(view)) = &mut self.object_mut(id)?.kind else {
            return Err(sake::win::state("見え方でないオブジェクト"));
        };
        Ok(view)
    }

    /// 面 `this` の、種類 `role` の見え方の番号。
    pub(super) fn view(&self, api: &'static str, this: u32, role: Role) -> Result<(Id, &View), End> {
        let id = self.id(api, this)?;
        self.view_of(id).filter(|view| view.role == role).map(|view| (id, view)).ok_or(unsupported(api, D3d11Case::NotView))
    }

    /// 面 `this` の、どの種類でもよい見え方。
    pub(super) fn any_view(&self, api: &'static str, this: u32) -> Result<&View, End> {
        self.view_of(self.id(api, this)?).ok_or(unsupported(api, D3d11Case::NotView))
    }
}
