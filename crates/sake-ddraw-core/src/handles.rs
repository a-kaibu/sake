//! Direct3D 5 までのテクスチャのハンドル。初めは面の番地で、IDirect3DDevice・2::SwapTextureHandles で入れ替わる
//! (guest/d3d1old.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

#[cfg(test)]
mod tests;

/// 入れ替える二つの面の番地。
#[derive(Clone, Copy, Debug)]
pub struct Swap {
    /// 一つ目の面。
    pub first: u32,
    /// 二つ目の面。
    pub second: u32,
}

/// 番地と違うハンドルを持つ面の表: ハンドルから面の番地へ。
#[derive(Debug, Default, Save)]
pub struct Handles(BTreeMap<u32, u32>);

impl Handles {
    /// ハンドル `handle` の指す面の番地。
    #[must_use]
    pub fn core_of(&self, handle: u32) -> u32 {
        self.0.get(&handle).copied().absent(Absent::NotFound, handle)
    }

    /// 面 `core` のハンドル。
    #[must_use]
    pub fn handle_of(&self, core: u32) -> u32 {
        self.0.iter().find(|(_, at)| **at == core).map(|(handle, _)| *handle).absent(Absent::NotFound, core)
    }

    /// 二つの面のハンドルを入れ替える。
    pub fn swap(&mut self, Swap { first, second }: Swap) {
        let [one, two] = [self.handle_of(first), self.handle_of(second)];
        for (handle, core) in [(one, second), (two, first)] {
            if handle == core {
                self.0.remove(&handle);
            } else {
                self.0.insert(handle, core);
            }
        }
    }

    /// 消える面 `core` を指すハンドルを忘れる。
    pub fn forget(&mut self, core: u32) {
        self.0.retain(|_, at| *at != core);
    }
}
