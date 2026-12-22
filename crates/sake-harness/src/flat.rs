//! 64 ビットの番地の、続いた一つの領域のメモリ。

use sake_isa::{Access, Addr64, Bus, Cause, MemFault};

/// `base` から `bytes` の続くメモリ。`read_only` から後は読むだけ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flat {
    /// 最初の番地。
    pub base: u64,
    /// 読むだけの部分の最初の番地。
    pub read_only: u64,
    /// 内容。
    pub bytes: Vec<u8>,
}

impl Flat {
    /// 番地 `addr` のバイトの、`bytes` での位置。領域の外なら `None`。
    #[must_use]
    pub fn offset(&self, addr: u64) -> Option<usize> {
        usize::try_from(addr.checked_sub(self.base)?).ok().filter(|at| *at < self.bytes.len())
    }

    /// `addr` から `len` バイトの、`bytes` での位置。
    ///
    /// # Errors
    ///
    /// 許されない最初の番地の失敗: 領域の外なら `NotPresent`、読むだけの部分への書き込みなら `Protection`。
    pub fn range(&self, addr: Addr64, len: usize, access: Access) -> Result<core::ops::Range<usize>, MemFault<Addr64>> {
        let mut places = 0..0;
        for (count, distance) in (1usize..=len).zip(0u64..) {
            let addr = addr.wrapping_add(distance);
            let Some(at) = self.offset(addr.get()) else { return Err(MemFault { addr, access, cause: Cause::NotPresent }) };
            if access == Access::Write && addr.get() >= self.read_only {
                return Err(MemFault { addr, access, cause: Cause::Protection });
            }
            if count == 1 {
                places.start = at;
            }
            places.end = at.saturating_add(1);
        }
        Ok(places)
    }

    /// 読み出しか、命令の読み出し。
    fn read(&self, addr: Addr64, out: &mut [u8], access: Access) -> Result<(), MemFault<Addr64>> {
        let range = self.range(addr, out.len(), access)?;
        for (byte, value) in out.iter_mut().zip(self.bytes.get(range).unwrap_or_default()) {
            *byte = *value;
        }
        Ok(())
    }
}

impl Bus<Addr64> for Flat {
    fn load(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.read(addr, out, Access::Read)
    }

    fn fetch(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.read(addr, out, Access::Execute)
    }

    fn store(&mut self, addr: Addr64, data: &[u8]) -> Result<(), MemFault<Addr64>> {
        let range = self.range(addr, data.len(), Access::Write)?;
        for (byte, value) in self.bytes.get_mut(range).unwrap_or_default().iter_mut().zip(data) {
            *byte = *value;
        }
        Ok(())
    }
}
