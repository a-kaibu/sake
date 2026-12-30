//! 資源の見え方 (ID3D11ShaderResourceView・RenderTargetView・DepthStencilView・UnorderedAccessView) の引き当て。

use super::Kind as Child;
use sake::end::End;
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
}
