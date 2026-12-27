//! glPushClientAttrib と glPopClientAttrib の積み場。

use sake_save::Save;
use super::{Arrays, CLIENT_DEPTH, PIXEL_STORE_BIT, VERTEX_ARRAY_BIT};
use crate::context::Context;
use crate::error::GlError;
use crate::pixel::Store;

/// glPushClientAttrib の積んだもの。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub(crate) struct Saved {
    /// 戻すものを選ぶビット。
    #[save(1)]
    mask: u32,
    /// 頂点の配列。
    #[save(2)]
    arrays: Arrays,
    /// 渡す画像の並び。
    #[save(3)]
    unpack: Store,
    /// 受け取る画像の並び。
    #[save(4)]
    pack: Store,
}

impl Context {
    /// 頂点の配列と画像の並びを積む (glPushClientAttrib)。
    ///
    /// # 契約
    /// - 拒む: 積み場が一杯なら [`GlError::StackOverflow`]
    /// - 後: 今の配列と画像の並びと `mask` を積む @test(client_state_comes_back)
    /// - 失敗: 何も変えない @test(client_state_comes_back)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), GlError>)]
    pub fn push_client(&mut self, mask: u32) -> Result<(), GlError> {
        if self.client.len() >= CLIENT_DEPTH {
            return Err(GlError::StackOverflow);
        }
        self.client.push(Saved { mask, arrays: self.arrays, unpack: self.unpack, pack: self.pack });
        Ok(())
    }

    /// 最後に積んだ頂点の配列と画像の並びを戻す (glPopClientAttrib)。
    ///
    /// # 契約
    /// - 拒む: 積んだものが無ければ [`GlError::StackUnderflow`]
    /// - 後: 積んだときの `mask` のビットの選ぶものだけが戻る @test(client_state_comes_back)
    /// - 失敗: 何も変えない @test(client_state_comes_back)
    pub fn pop_client(&mut self) -> Result<(), GlError> {
        let Saved { mask, arrays, unpack, pack } = self.client.pop().ok_or(GlError::StackUnderflow)?;
        if mask & VERTEX_ARRAY_BIT != 0 {
            self.arrays = arrays;
        }
        if mask & PIXEL_STORE_BIT != 0 {
            (self.unpack, self.pack) = (unpack, pack);
        }
        Ok(())
    }
}
