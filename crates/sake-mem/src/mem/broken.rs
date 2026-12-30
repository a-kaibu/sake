//! 壊れたメモリの伝え方と、実行器への見せ方。

use super::*;

/// メモリの経路そのものの障害。ゲストのアクセスの失敗 ([`MemFault`]) とは別である。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryBroken {
    /// kome が失敗を返した。
    Kernel(kome::Error),
    /// kome が指した実体の内容が無い、または短い。
    MissingContents(BackingId),
    /// 速い経路の表が当てた線形領域の位置を、領域が読み書きできない。
    TableOutsideRegion,
}

impl Bus for Memory<'_> {
    /// `read` と同じ。
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.read(Va::new(addr), out)
    }

    /// `out` の長さだけ命令のバイトを読んだ。
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.fetch_code(wide(addr), out).map_err(narrow)
    }

    /// `write` と同じ。
    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<(), MemFault>)]
    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.write(Va::new(addr), data)
    }
}
