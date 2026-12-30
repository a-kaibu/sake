//! 直ちの文脈 (ID3D11DeviceContext) の、文脈そのものを尋ねる方法。

use crate::dxgi::object::ended;
use sake_d3d11_core::object::lookup;
use sake::end::End;
use crate::dxgi::Dxgi;
use sake_d3d11_core::lives::Id;

impl Dxgi {
    /// 面 `this` (文脈か ID3D10Device) の文脈の番号。
    pub(super) fn context(&self, api: &'static str, this: u32) -> Result<Id, End> {
        lookup::context(&self.objects, this).map_err(|halt| ended(api, halt))
    }

    /// 装置 `device` が D3D10 の面に答えるか。D3D10 の装置か、状態の物を作った装置。
    pub(crate) fn answers_ten(&self, device: Id) -> Result<bool, End> {
        Ok(self.object(device)?.held().len() > 1)
    }
}
