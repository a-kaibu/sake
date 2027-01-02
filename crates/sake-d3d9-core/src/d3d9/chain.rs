//! IDirect3DSwapChain9 の状態と、裏の面の連なり。

use sake_save::Save;

use super::image::Pixels;
use super::present::Present;

/// スワップチェーンの裏の面の連なり。
#[derive(Debug, Save)]
pub struct Backs {
    /// 0 番の裏の面。Present が表へ出す。
    pub first: u32,
    /// Present で画素を回す連なり。FLIP でなく裏の面が一つなら無い。
    pub flip: Option<Flip>,
}

/// Present で画素を回す連なりの、0 番の後の裏の面と表の面。
#[derive(Debug, Save)]
pub struct Flip {
    /// 1 番からの裏の面。
    pub later: Vec<u32>,
    /// 表に出ている面の画素。
    pub front: Pixels,
}

impl Backs {
    /// 全ての裏の面。
    ///
    /// # 契約
    /// - 後: 0 番からの番号の順の番地 @test(tests::the_backs_are_listed_in_order)
    #[must_use]
    pub fn all(&self) -> Vec<u32> {
        let mut found = vec![self.first];
        found.extend_from_slice(self.later());
        found
    }

    /// 1 番からの裏の面。
    ///
    /// # 契約
    /// - 後: 番号の順の番地。裏の面が一つなら空 @test(tests::the_backs_are_listed_in_order)
    #[must_use]
    pub const fn later(&self) -> &[u32] {
        match &self.flip {
            Some(flip) => flip.later.as_slice(),
            None => &[],
        }
    }
}

/// IDirect3DSwapChain9 の状態。
#[derive(Debug, Save)]
pub struct Chain {
    /// 作った装置のオブジェクト。
    pub device: u32,
    /// 決めた D3DPRESENT_PARAMETERS。窓は表へ出す先。
    pub settled: Present,
    /// 裏の面のオブジェクト。
    pub backs: Backs,
}

#[cfg(test)]
mod tests;
