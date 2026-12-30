//! 裏の面の並び。

use sake_save::Save;

use super::lock::Latching;

/// D3DERR_DEVICELOST。
pub const DEVICELOST: u32 = 0x8876_0868;

/// 裏の面の並び。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Chain {
    /// 裏の面。
    pub backs: Vec<u32>,
    /// 描く窓。
    pub window: u32,
    /// 表への出し方 (D3DSWAPEFFECT)。
    pub swap: u32,
    /// 出し方が FLIP のときの表の面 (他は 0)。Present のたびに、表と裏の面の画素が一つずつ順に回る。
    pub front: u32,
}

impl Chain {
    /// 並びの持つ面: 裏の面と、あれば表の面。
    ///
    /// # 契約
    /// - 後: 裏の面の並びの後に、表の面があればそれ @test(sake::guests d3d8flip::the_default_host_matches_windows)
    pub fn surfaces(&self) -> impl Iterator<Item = u32> {
        self.backs.iter().copied().chain((self.front != 0).then_some(self.front))
    }
}

/// 裏の面の並びを持ちうる、オブジェクトの種類。
pub trait Chained: Latching {
    /// IDirect3DDevice8 なら、その並びと、Reset に失敗して失われたか。
    fn device_chain(&self) -> Option<(&Chain, bool)>;

    /// IDirect3DSwapChain8 なら、その並び。
    fn swap_chain(&self) -> Option<&Chain>;
}
