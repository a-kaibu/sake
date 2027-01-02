//! 空きを探して確保する・解放する。

use super::Gap;
use kome::{Prot, Resource};
use sake_winapi::step::Halt;

use super::{broken, Allocation, Origin, Vm};
use crate::boundary::{SYSTEM_FIRST, SYSTEM_LAST, USER_FIRST, USER_LAST};
use crate::memory::alloc::{GRANULE, top_of_gap};
use crate::memory::pages::{PAGE, Pages};
use crate::memory::protect::PageProtect;
use crate::memory::regions::{Ends, Region};

/// `PAGE_EXECUTE_WRITECOPY`。
const PAGE_EXECUTE_WRITECOPY: u32 = 0x80;

const USER: Region = Region { base: USER_FIRST, len: Ends { first: USER_FIRST, last: USER_LAST }.len() };
const SYSTEM: Region = Region { base: SYSTEM_FIRST, len: Ends { first: SYSTEM_FIRST, last: SYSTEM_LAST }.len() };

/// 予約して先頭を確定する大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Reserving {
    /// 予約するバイト数。
    pub len: u32,
    /// 確定するバイト数。
    pub commit: u32,
}

/// 確保が取れたか。取れなければ、尽きた資源。
pub type Taken = Result<u32, Resource>;

impl Vm<'_> {
    /// 利用者の範囲の下からの、`len` バイトの空き。
    ///
    /// # Errors
    /// kome の失敗。
    pub fn find_user(&mut self, len: u32) -> Result<Option<u32>, Halt> {
        self.mapper.find_free(Gap { len, align: GRANULE, within: USER })
    }

    /// 利用者の範囲の上からの、`len` バイトの空き (`MEM_TOP_DOWN`)。
    ///
    /// # Errors
    /// kome の失敗。
    pub fn find_user_top(&mut self, len: u32) -> Result<Option<u32>, Halt> {
        const END: u32 = USER.base.wrapping_add(USER.len);
        let mut highest = None;
        let mut at = USER.base;
        while at < END {
            let (gap_end, next) = match self.mapper.next(at)? {
                Some(mapping) => (mapping.first, mapping.last.saturating_add(1)),
                None => (END, END),
            };
            highest = top_of_gap(&(at..gap_end.min(END)), len).or(highest);
            at = next;
        }
        Ok(highest)
    }

    /// `len` バイトを読み書きで確定して確保する。
    ///
    /// # Errors
    /// kome の失敗。
    pub fn allocate(&mut self, len: u32, origin: Origin) -> Result<Taken, Halt> {
        self.allocate_as(len, origin, PageProtect::ReadWrite)
    }

    /// `len` バイトを権限 `protect` で確定して確保する。
    ///
    /// # Errors
    /// kome の失敗。
    pub fn allocate_as(&mut self, len: u32, origin: Origin, protect: PageProtect) -> Result<Taken, Halt> {
        let Some(base) = self.find_user(len)? else { return Ok(Err(Resource::Mappings)) };
        if let Err(resource) = self.mapper.commit(Region { base, len }, protect.prot())? {
            return Ok(Err(resource));
        }
        self.space.allocations.insert(base, Allocation { len, protect: protect.value(), origin });
        Ok(Ok(base))
    }

    /// 読むだけの 1 ページの、イメージの表の見出しを確保する。
    ///
    /// # Errors
    /// kome の失敗。
    pub fn table_header(&mut self) -> Result<Taken, Halt> {
        let Some(base) = self.find_user(PAGE)? else { return Ok(Err(Resource::Mappings)) };
        if let Err(resource) = self.mapper.commit(Region { base, len: PAGE }, Prot::READ)? {
            return Ok(Err(resource));
        }
        self.space.allocations.insert(base, Allocation { len: PAGE, protect: PAGE_EXECUTE_WRITECOPY, origin: Origin::Image });
        Ok(Ok(base))
    }

    /// `len` バイトを予約し、先頭の `commit` バイトのページを確定する。確定できなければ予約も返す。
    ///
    /// # Errors
    /// kome の失敗。
    pub fn reserve_committing(&mut self, Reserving { len, commit }: Reserving, origin: Origin) -> Result<Taken, Halt> {
        let Some(base) = self.find_user(len)? else { return Ok(Err(Resource::Mappings)) };
        if let Err(resource) = self.mapper.reserve(Region { base, len })? {
            return Ok(Err(resource));
        }
        self.space.allocations.insert(base, Allocation { len, protect: PageProtect::ReadWrite.value(), origin });
        if commit == 0 {
            return Ok(Ok(base));
        }
        match self.commit_pages(Region { base, len: commit }.pages(), Prot::READ_WRITE)? {
            Ok(()) => Ok(Ok(base)),
            Err(resource) => {
                self.release(base)?;
                Ok(Err(resource))
            }
        }
    }

    /// 予約した範囲の `region` のページを読み書きで確定する。
    ///
    /// # Errors
    /// kome の失敗か、番地が 32 ビットを超える。
    pub fn commit_reserved(&mut self, region: Region) -> Result<Result<(), Resource>, Halt> {
        let end = region.end().ok_or(broken("確定の範囲の終わり"))?;
        self.commit_pages(Pages { first: region.base, end }, Prot::READ_WRITE)
    }

    /// 先頭が `base` の確保を外す。
    ///
    /// # Errors
    /// 確保の記録が無いか、kome の失敗。
    pub fn release(&mut self, base: u32) -> Result<(), Halt> {
        let allocation = self.space.allocations.remove(&base).ok_or(broken("記録の無い確保を外す"))?;
        let region = Region { base, len: allocation.len };
        self.space.marks.forget(region.pages());
        self.mapper.give_back(region)
    }

    /// システムの範囲に、記録を持たない `len` バイトを読み書きで置く。
    ///
    /// # Errors
    /// kome の失敗。
    pub fn system_block(&mut self, len: u32) -> Result<Taken, Halt> {
        let Some(base) = self.mapper.find_free(Gap { len, align: PAGE, within: SYSTEM })? else { return Ok(Err(Resource::Mappings)) };
        Ok(self.mapper.commit(Region { base, len }, Prot::READ_WRITE)?.map(|()| base))
    }

    /// [`Vm::system_block`] で置いた 1 ページを外す。
    ///
    /// # Errors
    /// システムの範囲の外か、kome の失敗。
    pub fn release_system_page(&mut self, base: u32) -> Result<(), Halt> {
        if !(SYSTEM_FIRST..=SYSTEM_LAST).contains(&base) {
            return Err(broken("システムの範囲の外のページを記録なしに外す"));
        }
        self.mapper.give_back(Region { base, len: PAGE })
    }
}
