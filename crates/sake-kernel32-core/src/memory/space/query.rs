//! `VirtualQuery` と、番地のページの見え方。

use std::ops::Range;

use kome::Prot;
use sake_geom::Span;
use sake_mem::copies::copy_protect;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeSet;
use sake_winapi::error::WinError;
use sake_winapi::step::Halt;

use super::fixed::{Fixed, free, next_fixed};
use super::{MEM_PRIVATE, Origin, Shape, Vm, broken};
use crate::boundary::{HIGH_END, HIGH_FIRST, HIGH_RESERVE, USER_FIRST, USER_LAST, USER_LIMIT};
use crate::memory::alloc::{MEM_COMMIT, MEM_RESERVE};
use crate::memory::pages::{PAGE, Pages};
use crate::memory::protect::{PAGE_GUARD, PageProtect, Protection, executed};
use crate::memory::regions::Region;

/// `MEM_FREE`。
pub const MEM_FREE: u32 = 0x1_0000;

/// `MEMORY_BASIC_INFORMATION` の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BasicInfo {
    /// `BaseAddress`。
    pub base: u32,
    /// `AllocationBase`。
    pub allocation: u32,
    /// `AllocationProtect`。
    pub allocation_protect: u32,
    /// `RegionSize`。
    pub size: u32,
    /// `State`。
    pub state: u32,
    /// `Protect`。
    pub protect: u32,
    /// `Type`。
    pub kind: u32,
}

impl BasicInfo {
    /// 32 ビットの構造体のバイト数。
    pub const LEN: u32 = 28;

    /// 32 ビットの構造体のバイト。
    #[must_use]
    pub fn bytes(self) -> [u8; 28] {
        let fields = [self.base, self.allocation, self.allocation_protect, self.size, self.state, self.protect, self.kind];
        let mut out = [0u8; 28];
        for (chunk, value) in out.as_chunks_mut::<4>().0.iter_mut().zip(fields) {
            *chunk = value.to_le_bytes();
        }
        out
    }
}

/// 番地 1 つの見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// 利用者の範囲の外。
    Outside,
    /// 何も確定していない。
    Empty,
    /// 確定したページ。
    Page {
        /// `PAGE_*`。
        protect: u32,
        /// 同じ権限が続く範囲の終わり。
        end: u32,
    },
}

/// 見える権限の `PAGE_*`。書くまで共有するページと、まだ書いていない写しのページは書き込み時の複製と答える。
fn shown_protect(prot: Prot, copy: bool) -> Result<u32, Halt> {
    let open = prot.unguarded();
    if open.is_copy_on_write() || (copy && open.allows(kome::Access::Write)) {
        return Ok(copy_protect(open) | if prot.is_guarded() { PAGE_GUARD } else { 0 });
    }
    Ok(Protection::from_prot(prot).ok_or(broken("PAGE_* に無い権限"))?.value())
}

impl Vm<'_> {
    /// `VirtualQuery`。`patched` は読み込みで書き換えたページ。
    ///
    /// # Errors
    /// 利用者の範囲の外の番地は `Ok(Err(87))`。測っていない確保は [`Halt::Refused`]。
    pub fn virtual_query(&mut self, addr: u32, patched: &BTreeSet<u32>) -> Result<Result<BasicInfo, WinError>, Halt> {
        let page = addr & !PAGE.wrapping_sub(1);
        if (HIGH_FIRST..HIGH_END).contains(&addr) {
            let protect = PageProtect::ReadOnly.value();
            return Ok(Ok(BasicInfo { base: page, allocation: HIGH_RESERVE, allocation_protect: protect, size: Pages { first: page, end: HIGH_END }.len(), state: MEM_RESERVE, protect: 0, kind: MEM_PRIVATE }));
        }
        if addr > USER_LIMIT {
            return Ok(Err(WinError::INVALID_PARAMETER));
        }
        if let Some(area) = Fixed::at(addr) {
            return self.fixed_query(page, area).map(Ok);
        }
        let Some((allocation_base, allocation)) = self.space.at(addr) else {
            let fixed = next_fixed(page);
            if page > USER_LAST {
                return Ok(Ok(free(page, fixed)));
            }
            let start = self.mapper.next(page.max(USER_FIRST))?.map(|mapping| mapping.first);
            let end = start.map(|start| start.min(fixed)).absent(Absent::Omitted, fixed);
            if end <= page {
                return Err(broken("利用者の範囲に記録の無いマッピングがある"));
            }
            return Ok(Ok(free(page, end)));
        };
        let kind = match allocation.origin.query_type() {
            Shape::Same(kind) => kind,
            Shape::Unmeasured(case) => return Err(Halt::Refused(case.into())),
        };
        let end = Region { base: allocation_base, len: allocation.len }.end().ok_or(broken("確保の終わり"))?;
        let (committed, size) = self.same_run(Pages { first: page, end })?;
        let next = Region { base: page, len: size }.pages().end;
        if allocation.origin == Origin::Image && patched.range(page..next).next().is_some() {
            return Err(Halt::Refused(crate::cases::Kernel32Case::RelocatedWritablePage.into()));
        }
        let (state, protect) = match committed {
            None => (MEM_RESERVE, 0),
            Some(protect) => (MEM_COMMIT, protect),
        };
        Ok(Ok(BasicInfo { base: page, allocation: allocation_base, allocation_protect: allocation.protect, size, state, protect, kind }))
    }

    /// `pages` の先頭から `PAGE_*` が同じ並びの、権限とバイト数。
    pub(crate) fn same_run(&mut self, pages: Pages) -> Result<(Option<u32>, u32), Halt> {
        let (head, mut at) = self.mapping_run(pages.first..pages.end)?;
        while at < pages.end {
            let (committed, next) = self.mapping_run(at..pages.end)?;
            if committed != head {
                break;
            }
            at = next;
        }
        Ok((head, Pages { first: pages.first, end: at }.len()))
    }

    /// `at` を含むマッピングの、見える `PAGE_*` と、その並びの終わり。
    ///
    /// # Errors
    /// `at` が置かれていないか、kome の失敗。
    pub fn mapping_run(&mut self, Range { start: at, end }: Range<u32>) -> Result<(Option<u32>, u32), Halt> {
        match self.mapping_span(at, end)? {
            (None, until) => Ok((None, until)),
            (Some(prot), until) => {
                let (copy, split) = self.mapper.unwritten(at..until);
                let shown = shown_protect(prot, copy)?;
                let (execute, marked) = self.space.marks.execute_run(&(at..split));
                Ok((Some(if execute { executed(shown) } else { shown }), marked))
            }
        }
    }

    /// 番地 `addr` の見え方。
    ///
    /// # Errors
    /// kome の失敗。
    pub fn look(&mut self, addr: u32) -> Result<Look, Halt> {
        if (HIGH_FIRST..HIGH_END).contains(&addr) {
            return Ok(Look::Empty);
        }
        if addr > USER_LIMIT {
            return Ok(Look::Outside);
        }
        let page = addr & !PAGE.wrapping_sub(1);
        if !self.mapper.next(page)?.is_some_and(|mapping| mapping.first <= page && mapping.backed) {
            return Ok(Look::Empty);
        }
        let (protect, end) = match self.space.at(addr) {
            Some((base, allocation)) => {
                let (protect, len) = self.same_run(Pages { first: page, end: Region { base, len: allocation.len }.pages().end })?;
                (protect, Region { base: page, len }.pages().end)
            }
            None => self.mapping_run(page..USER_LIMIT.wrapping_add(1))?,
        };
        Ok(protect.map(|protect| Look::Page { protect, end }).absent(Absent::Omitted, Look::Empty))
    }

    /// `range` のバイトが全て読めるか。
    ///
    /// # Errors
    /// kome の失敗。
    pub fn readable(&mut self, range: Span<u32>) -> Result<bool, Halt> {
        let Some(pages) = Pages::covering(range) else { return Ok(false) };
        let mut at = pages.first;
        while at < pages.end {
            let Look::Page { protect, end } = self.look(at)? else { return Ok(false) };
            if protect & PAGE_GUARD != 0 || protect == PageProtect::NoAccess.value() {
                return Ok(false);
            }
            at = end;
        }
        Ok(true)
    }
}
