//! `VirtualAlloc`・`VirtualProtect`・`VirtualFree` の、写像の見え方でない所。

use kome::Prot;
use sake_geom::Span;
use sake_winapi::error::WinError;
use sake_winapi::step::Halt;

use super::{Allocation, Origin, Vm};
use crate::boundary::USER_LAST;
use crate::cases::Kernel32Case;
use crate::memory::alloc::{self, AllocKind, Kind, Refused, Side, alloc_kind};
use crate::memory::marks::Changed;
use crate::memory::pages::{PAGE, Pages};
use crate::memory::protect::{PageProtect, Protect, Protection, protect};
use crate::memory::regions::Region;

/// `MEM_DECOMMIT`。
pub const MEM_DECOMMIT: u32 = 0x4000;
/// `MEM_RELEASE`。
pub const MEM_RELEASE: u32 = 0x8000;

/// `VirtualAlloc` の引数。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// `lpAddress`。
    pub addr: u32,
    /// `dwSize`。
    pub size: u32,
    /// `flAllocationType`。
    pub kind: u32,
    /// `flProtect`。
    pub protect: u32,
}

/// `VirtualProtect` を断る答え: 最後のエラーと、前の権限に書く値。
pub type Unprotected = (WinError, u32);

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 触ると例外になる権限か (固定したページの印を外す)。
#[must_use]
pub const fn faults(prot: Prot) -> bool {
    matches!(prot, Prot::NONE) || prot.is_guarded()
}

impl Vm<'_> {
    /// `addr` を含む `VirtualAlloc` の確保の範囲。他の所が取った確保は測っていない。
    fn region_of(&self, addr: u32) -> Result<Option<Region>, Halt> {
        match self.space.at(addr) {
            None => Ok(None),
            Some((base, Allocation { len, protect: _, origin: Origin::Virtual })) => Ok(Some(Region { base, len })),
            Some(_) => Err(refused(Kernel32Case::AddressInForeignAllocation)),
        }
    }

    /// 権限を変えた印を残す。
    pub(crate) fn mark(&mut self, pages: Pages, protection: Protection) {
        self.space.marks.changed(pages, Changed { execute: protection.page() == PageProtect::Execute, faults: faults(protection.prot()) });
    }

    /// `VirtualAlloc`。
    ///
    /// # Errors
    /// 断る引数は `Ok(Err(エラー))`。測っていない使い方は [`Halt::Refused`]。
    pub fn virtual_alloc(&mut self, Asked { addr, size, kind, protect: value }: Asked) -> Result<Result<u32, WinError>, Halt> {
        let (kind, side) = match alloc_kind(kind) {
            Kind::Valid(kind, side) => (kind, side),
            Kind::Invalid => return Ok(Err(WinError::INVALID_PARAMETER)),
            Kind::Special => return Err(refused(Kernel32Case::OtherAllocationType)),
        };
        let protection = match protect(value) {
            Protect::Valid(protection) => protection,
            Protect::Invalid | Protect::WriteCopy(_) => return Ok(Err(WinError::INVALID_PARAMETER)),
            Protect::PageCache => return Err(refused(Kernel32Case::PageCache)),
        };
        if size == 0 || (1..crate::boundary::USER_FIRST).contains(&addr) {
            return Ok(Err(WinError::INVALID_PARAMETER));
        }
        if kind != AllocKind::Commit || addr == 0 {
            return self.reserve_region(Span { start: addr, len: size }, protection, kind != AllocKind::Reserve, side);
        }
        let Some(pages) = Pages::covering(Span { start: addr, len: size }) else { return Ok(Err(WinError::INVALID_ADDRESS)) };
        let Some(region) = self.region_of(pages.first)? else { return Ok(Err(WinError::INVALID_ADDRESS)) };
        if !pages.within(Span { start: region.base, len: region.len }) {
            return Ok(Err(WinError::INVALID_ADDRESS));
        }
        if self.commit_pages(pages, protection.prot())?.is_err() {
            return Ok(Err(WinError::NOT_ENOUGH_MEMORY));
        }
        self.mark(pages, protection);
        Ok(Ok(pages.first))
    }

    fn reserve_region(&mut self, Span { start: addr, len: size }: Span<u32>, protection: Protection, commit: bool, side: Side) -> Result<Result<u32, WinError>, Halt> {
        let region = if addr == 0 {
            let Some(len) = size.checked_next_multiple_of(PAGE) else { return Ok(Err(WinError::NOT_ENOUGH_MEMORY)) };
            let found = match side {
                Side::Low => self.find_user(len)?,
                Side::High => self.find_user_top(len)?,
            };
            let Some(base) = found else { return Ok(Err(WinError::NOT_ENOUGH_MEMORY)) };
            Region { base, len }
        } else {
            let Span { start: base, len } = match alloc::placed(Span { start: addr, len: size }, USER_LAST) {
                Ok(placed) => placed,
                Err(Refused::Wraps) => return Ok(Err(WinError::INVALID_ADDRESS)),
                Err(Refused::Outside) => return Err(refused(Kernel32Case::AddressOutsideUserRange)),
            };
            let last = base.saturating_add(len.saturating_sub(1));
            if self.mapper.next(base)?.is_some_and(|mapping| mapping.first <= last) {
                return Ok(Err(WinError::INVALID_ADDRESS));
            }
            Region { base, len }
        };
        if self.mapper.reserve(region)?.is_err() {
            return Ok(Err(WinError::NOT_ENOUGH_MEMORY));
        }
        self.space.allocations.insert(region.base, Allocation { len: region.len, protect: protection.value(), origin: Origin::Virtual });
        if commit {
            let pages = region.pages();
            if self.commit_pages(pages, protection.prot())?.is_err() {
                self.release(region.base)?;
                return Ok(Err(WinError::NOT_ENOUGH_MEMORY));
            }
            self.mark(pages, protection);
        }
        Ok(Ok(region.base))
    }

    /// 写像の見え方でないメモリの `VirtualProtect`。前の権限を返す。
    ///
    /// # Errors
    /// 断る引数は `Ok(Err((エラー, 前の権限に書く値)))`。測っていない使い方は [`Halt::Refused`]。
    pub fn virtual_protect(&mut self, range: Span<u32>, value: u32) -> Result<Result<u32, Unprotected>, Halt> {
        Ok(self.protect_private(range, value)?.map_err(|error| (error, if error == WinError::INVALID_ADDRESS { PageProtect::NoAccess.value() } else { 0 })))
    }

    fn protect_private(&mut self, Span { start: addr, len: size }: Span<u32>, value: u32) -> Result<Result<u32, WinError>, Halt> {
        let image = self.space.at(addr).is_some_and(|(_, allocation)| matches!(allocation.origin, Origin::Image | Origin::ImageView(_)));
        let protection = match protect(value) {
            Protect::Valid(protection) => protection,
            Protect::WriteCopy(written) if image && !written.is_guarded() => written,
            Protect::WriteCopy(_) if image => return Err(refused(Kernel32Case::PageWriteCopy)),
            Protect::Invalid | Protect::WriteCopy(_) => return Ok(Err(WinError::INVALID_PARAMETER)),
            Protect::PageCache => return Err(refused(Kernel32Case::PageCache)),
        };
        if size == 0 {
            return Ok(Err(WinError::INVALID_PARAMETER));
        }
        let Some(pages) = Pages::covering(Span { start: addr, len: size }) else { return Ok(Err(WinError::INVALID_ADDRESS)) };
        let region = match self.space.at(pages.first) {
            None => return Ok(Err(WinError::INVALID_ADDRESS)),
            Some((base, Allocation { len, protect: _, origin: Origin::Virtual | Origin::Image })) => Span { start: base, len },
            Some(_) => return Err(refused(Kernel32Case::AddressInForeignAllocation)),
        };
        if !pages.within(region) {
            return Ok(Err(WinError::INVALID_ADDRESS));
        }
        let runs = self.runs(pages)?;
        if runs.iter().any(|(_, committed)| committed.is_none()) {
            return Ok(Err(WinError::INVALID_ADDRESS));
        }
        let (Some(old), _) = self.mapping_run(pages.first..pages.end)? else { return Ok(Err(WinError::INVALID_ADDRESS)) };
        for (run, committed) in runs {
            if committed != Some(protection.prot()) {
                self.mapper.protect(Region { base: run.first, len: run.len() }, protection.prot())?.map_err(Halt::Exhausted)?;
            }
        }
        self.mark(pages, protection);
        Ok(Ok(old))
    }

    /// 写像の見え方でないメモリの `VirtualFree`。
    ///
    /// # Errors
    /// 断る引数は `Ok(Err(エラー))`。測っていない使い方は [`Halt::Refused`]。
    pub fn virtual_free(&mut self, Span { start: addr, len: size }: Span<u32>, kind: u32) -> Result<Result<(), WinError>, Halt> {
        match kind {
            MEM_RELEASE if size != 0 => Ok(Err(WinError::INVALID_PARAMETER)),
            MEM_RELEASE => match self.space.allocations.get(&addr) {
                None => Ok(Err(WinError::INVALID_ADDRESS)),
                Some(Allocation { origin: Origin::Virtual, .. }) => {
                    self.release(addr)?;
                    Ok(Ok(()))
                }
                Some(_) => Err(refused(Kernel32Case::FreeForeignAllocation)),
            },
            MEM_DECOMMIT => self.decommit(Span { start: addr, len: size }),
            _ => Ok(Err(WinError::INVALID_PARAMETER)),
        }
    }

    fn decommit(&mut self, Span { start: addr, len: size }: Span<u32>) -> Result<Result<(), WinError>, Halt> {
        let Some(Region { base, len }) = self.region_of(addr)? else { return Ok(Err(WinError::INVALID_ADDRESS)) };
        let pages = if size == 0 {
            if addr != base {
                return Err(refused(Kernel32Case::PartialDecommitZero));
            }
            Region { base, len }.pages()
        } else {
            match Pages::covering(Span { start: addr, len: size }) {
                Some(pages) if pages.within(Span { start: base, len }) => pages,
                Some(_) | None => return Ok(Err(WinError::INVALID_ADDRESS)),
            }
        };
        for (run, committed) in self.runs(pages)? {
            if committed.is_some() {
                self.decommit_run(run)?;
            }
        }
        self.space.marks.forget(pages);
        Ok(Ok(()))
    }
}
