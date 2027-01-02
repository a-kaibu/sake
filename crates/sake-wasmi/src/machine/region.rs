//! wasm の線形メモリに置くゲストのメモリ。

use core::ops::Range;
use super::*;

/// Wasm の記憶の頁の大きさ。
pub(super) const WASM_PAGE: u64 = 1 << 16;

/// wasmi の実行器の Store の中の領域 ([`Region`])。
pub struct WasmiRegion {
    pub(super) shared: Rc<Common>,
    /// 領域の始まり ([`Setup::region_at`])。
    pub(super) base: u32,
}

impl WasmiRegion {
    /// 始まりが `base` で長さが `whole` の領域の `at` から `len` バイトの、`env.guest` の中の範囲。
    fn span(shared: &Shared, base: u32, whole: u64, at: u64, len: usize) -> Option<core::ops::Range<usize>> {
        if at.checked_add(u64::try_from(len).ok()?)? > whole {
            return None;
        }
        let start = usize::try_from(u64::from(base).checked_add(at)?).ok()?;
        let end = start.checked_add(len)?;
        (end <= shared.guest.data(&shared.store).len()).then_some(start..end)
    }
}

impl Region for WasmiRegion {
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(), RegionFull>)]
    fn reserve(&mut self, len: u64) -> Result<(), RegionFull> {
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| RegionFull)?;
        let Shared { store, guest } = &mut *shared;
        let have = u64::try_from(guest.data(&*store).len()).map_err(|_| RegionFull)?;
        let want = u64::from(self.base).checked_add(len).ok_or(RegionFull)?;
        if want > have {
            let pages = want.saturating_sub(have).div_ceil(WASM_PAGE);
            guest.grow(&mut *store, pages).map_err(|_| RegionFull)?;
        }
        // 前の実行の領域が使った所には、その内容が残っている。
        if len > self.shared.len.get() {
            let start = u64::from(self.base).saturating_add(self.shared.len.get());
            let old = usize::try_from(start).ok().zip(usize::try_from(want.min(have)).ok()).and_then(|(start, end)| guest.data_mut(&mut *store).get_mut(start..end));
            if let Some(old) = old {
                old.fill(0);
            }
            self.shared.len.set(len);
        }
        Ok(())
    }

    #[flux_rs::spec(fn(&Self, u64, &mut [u8]) -> bool)]
    fn read(&self, at: u64, out: &mut [u8]) -> bool {
        let Ok(shared) = self.shared.cell.try_borrow() else { return false };
        let Some(range) = Self::span(&shared, self.base, self.shared.len.get(), at, out.len()) else { return false };
        shared.guest.data(&shared.store).get(range).is_some_and(|bytes| {
            out.copy_from_slice(bytes);
            true
        })
    }

    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> bool)]
    fn write(&mut self, at: u64, data: &[u8]) -> bool {
        let Ok(mut shared) = self.shared.cell.try_borrow_mut() else { return false };
        let Some(range) = Self::span(&shared, self.base, self.shared.len.get(), at, data.len()) else { return false };
        let Shared { store, guest } = &mut *shared;
        guest.data_mut(store).get_mut(range).is_some_and(|bytes| {
            bytes.copy_from_slice(data);
            true
        })
    }

    #[flux_rs::spec(fn(&mut Self, Range<u64>) -> bool)]
    fn zero(&mut self, Range { start: at, end }: Range<u64>) -> bool {
        let Ok(mut shared) = self.shared.cell.try_borrow_mut() else { return false };
        let Some(range) = usize::try_from(end.saturating_sub(at)).ok().and_then(|len| Self::span(&shared, self.base, self.shared.len.get(), at, len)) else { return false };
        let Shared { store, guest } = &mut *shared;
        guest.data_mut(store).get_mut(range).is_some_and(|bytes| {
            bytes.fill(0);
            true
        })
    }
}

impl BlockRegion for WasmiRegion {
    fn base(&self) -> u32 {
        self.base
    }
}
