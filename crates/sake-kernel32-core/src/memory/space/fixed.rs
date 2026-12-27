//! 起動の時から決まった中身を持つ範囲 (境界の入口・環境・共有の領域) の `VirtualQuery`。

use sake_winapi::step::Halt;

use super::Vm;
use super::query::{BasicInfo, MEM_FREE};
use crate::boundary::{GATE_FIRST, GATE_LAST, SHARED_FIRST, SHARED_LAST, SYSTEM_FIRST, SYSTEM_LAST, USER_LIMIT};
use crate::memory::alloc::{MEM_COMMIT, MEM_RESERVE};
use crate::memory::pages::Pages;
use crate::memory::protect::PageProtect;
use crate::memory::space::{MEM_IMAGE, MEM_PRIVATE};

/// `PAGE_EXECUTE_WRITECOPY`。
const PAGE_EXECUTE_WRITECOPY: u32 = 0x80;

/// 決まった範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fixed {
    Entries,
    Environment,
    Shared,
}

impl Fixed {
    pub(crate) const fn at(addr: u32) -> Option<Self> {
        match addr {
            GATE_FIRST..=GATE_LAST => Some(Self::Entries),
            SYSTEM_FIRST..=SYSTEM_LAST => Some(Self::Environment),
            SHARED_FIRST..=SHARED_LAST => Some(Self::Shared),
            _ => None,
        }
    }

    pub(crate) const fn first(self) -> u32 {
        match self {
            Self::Entries => GATE_FIRST,
            Self::Environment => SYSTEM_FIRST,
            Self::Shared => SHARED_FIRST,
        }
    }

    pub(crate) const fn last(self) -> u32 {
        match self {
            Self::Entries => GATE_LAST,
            Self::Environment => SYSTEM_LAST,
            Self::Shared => SHARED_LAST,
        }
    }

    pub(crate) const fn info(self, page: u32, size: u32, committed: bool) -> BasicInfo {
        let (allocation_protect, protect, kind) = match self {
            Self::Entries => (PAGE_EXECUTE_WRITECOPY, PageProtect::ExecuteRead, MEM_IMAGE),
            Self::Environment => (PageProtect::ReadWrite.value(), PageProtect::ReadWrite, MEM_PRIVATE),
            Self::Shared => (PageProtect::ReadOnly.value(), PageProtect::ReadOnly, MEM_PRIVATE),
        };
        let (state, protect) = if committed { (MEM_COMMIT, protect.value()) } else { (MEM_RESERVE, 0) };
        BasicInfo { base: page, allocation: self.first(), allocation_protect, size, state, protect, kind }
    }
}

/// `page` より後の最初の決まった範囲の先頭。無ければ利用者の範囲の上の端の次。
pub(crate) const fn next_fixed(page: u32) -> u32 {
    if page < GATE_FIRST {
        GATE_FIRST
    } else if page < SYSTEM_FIRST {
        SYSTEM_FIRST
    } else if page < SHARED_FIRST {
        SHARED_FIRST
    } else {
        USER_LIMIT.wrapping_add(1)
    }
}

/// 確保に属さない空き。
pub(crate) const fn free(page: u32, end: u32) -> BasicInfo {
    BasicInfo { base: page, allocation: 0, allocation_protect: 0, size: Pages { first: page, end }.len(), state: MEM_FREE, protect: PageProtect::NoAccess.value(), kind: 0 }
}

impl Vm<'_> {
    pub(crate) fn fixed_query(&mut self, page: u32, area: Fixed) -> Result<BasicInfo, Halt> {
        let end = area.last().wrapping_add(1);
        match area {
            Fixed::Entries | Fixed::Shared => Ok(area.info(page, Pages { first: page, end }.len(), true)),
            Fixed::Environment => {
                let (committed, mut at) = self.placed_run(page, end)?;
                while at < end {
                    let (next, until) = self.placed_run(at, end)?;
                    if next != committed {
                        break;
                    }
                    at = until;
                }
                Ok(area.info(page, Pages { first: page, end: at }.len(), committed))
            }
        }
    }

    /// `at` から同じく置いてある (置いていない) 並びと、その終わり。
    fn placed_run(&mut self, at: u32, end: u32) -> Result<(bool, u32), Halt> {
        let Some(mapping) = self.mapper.next(at)? else { return Ok((false, end)) };
        if mapping.first > at {
            return Ok((false, mapping.first.min(end)));
        }
        Ok((mapping.backed, mapping.last.saturating_add(1).min(end)))
    }
}
