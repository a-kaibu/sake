//! 見え方の中のページへの VirtualAlloc・VirtualProtect・VirtualFree。見え方の外は [`Vm`] へ渡す。

use kome::{Prot, ProcessId};
use sake_geom::Span;
use sake_winapi::error::WinError;
use sake_winapi::step::Halt;

use super::rules::{Reprotect, commit_protect, reprotect, view_free};
use super::{Placed, Source, Views, refused, view_at};
use crate::cases::Kernel32Case;
use crate::memory::alloc::{AllocKind, Kind, alloc_kind};
use crate::memory::marks::Changed;
use crate::memory::pages::{PAGE, Pages};
use crate::memory::protect::PageProtect;
use crate::memory::regions::{Region, Seen};
use crate::memory::space::calls::{Asked, MEM_DECOMMIT, MEM_RELEASE, Unprotected, faults};
use crate::memory::space::{Space, View, broken};
use crate::sync::SectionKey;

/// 確保の記録 `space` のうち、写像 `section` の見え方を、先頭の順に。
fn views_of(space: &Space, section: SectionKey) -> impl Iterator<Item = Placed> {
    space.allocations.iter().filter_map(move |(&base, allocation)| {
        let view = allocation.mapped_view().filter(|view| view.section == section)?;
        Some(Placed { region: Region { base, len: allocation.len }, view })
    })
}

impl<F: Eq> Views<'_, F> {
    /// `VirtualAlloc`。写像の見え方の中の確定は写像を確定する。
    ///
    /// # Errors
    /// kome の失敗か、測っていない使い方。
    pub fn virtual_alloc(&mut self, asked: Asked) -> Result<Result<u32, WinError>, Halt> {
        if let Kind::Valid(AllocKind::Commit, _) = alloc_kind(asked.kind)
            && asked.addr != 0
            && let Some(placed) = view_at(self.vm.space, asked.addr)
        {
            return self.commit(placed, Span { start: asked.addr, len: asked.size }, asked.protect);
        }
        self.vm.virtual_alloc(asked)
    }

    /// `VirtualProtect`。前の権限を返し、断る時は前の権限に書く値を添える。
    ///
    /// # Errors
    /// kome の失敗か、測っていない使い方。
    pub fn virtual_protect(&mut self, range: Span<u32>, value: u32) -> Result<Result<u32, Unprotected>, Halt> {
        match view_at(self.vm.space, range.start) {
            Some(placed) => self.protect(placed, range, value),
            None => self.vm.virtual_protect(range, value),
        }
    }

    /// `VirtualFree`。
    ///
    /// # Errors
    /// kome の失敗か、測っていない使い方。
    pub fn virtual_free(&mut self, range: Span<u32>, kind: u32) -> Result<Result<(), WinError>, Halt> {
        if let Some(Placed { region, view }) = view_at(self.vm.space, range.start) {
            let at_base = region.base == range.start;
            if (kind == MEM_RELEASE && range.len == 0 && at_base) || kind == MEM_DECOMMIT {
                return self.free(view, kind == MEM_RELEASE, at_base).map(Err);
            }
        }
        self.vm.virtual_free(range, kind)
    }

    /// 見え方のページ `page` が写したページ (実体が写像の実体と違う) か。予約だけなら `None`。
    fn copied(&mut self, view: View, page: u32) -> Result<Option<bool>, Halt> {
        let backing = self.section(view.section)?.backing;
        Ok(self.vm.mapper.shown(page)?.map(|shown| shown != backing))
    }

    /// 見え方の中の `VirtualProtect`。成功すれば先頭のページの前の見え方。
    ///
    /// # 契約
    /// - 拒む: 大きさ 0、見え方の外にかかる範囲、予約だけのページ、ページごとに違う答え、測っていない組 ([`reprotect`]) なら `Halt`
    /// - 後: [`reprotect`] が INVALID_PARAMETER なら、受け取り先へ書く値 PAGE_NOACCESS とともに INVALID_PARAMETER (guest/filemap.golden の view.protect_exec、guest/filemap2.golden の copy.unwritten.protect_rw)。他は範囲の権限を変えて、先頭のページの前の見え方 @test(a_view_is_protected_as_one) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
    fn protect(&mut self, Placed { region, view }: Placed, range: Span<u32>, value: u32) -> Result<Result<u32, Unprotected>, Halt> {
        let unmeasured = || refused(Kernel32Case::UnmeasuredViewProtect);
        let inside = |pages: &Pages| range.len != 0 && pages.within(Span { start: region.base, len: region.len });
        let pages = Pages::covering(range).filter(inside).ok_or_else(unmeasured)?;
        let section = self.section(view.section)?.protect;
        let mut decided = None;
        let mut page = pages.first;
        while page < pages.end {
            let copied = self.copied(view, page)?.ok_or_else(unmeasured)?;
            let answer = reprotect(section, view.kind, copied, value);
            if decided.is_some_and(|before| before != answer) {
                return Err(unmeasured());
            }
            decided = Some(answer);
            page = page.wrapping_add(PAGE);
        }
        let prot = match decided {
            Some(Reprotect::To(prot)) => prot,
            Some(Reprotect::Invalid) => return Ok(Err((WinError::INVALID_PARAMETER, PageProtect::NoAccess.value()))),
            Some(Reprotect::Unmeasured) | None => return Err(unmeasured()),
        };
        let (Some(old), _) = self.vm.mapping_run(pages.first..pages.end)? else { return Err(unmeasured()) };
        self.set(pages, prot)?;
        self.vm.space.marks.changed(pages, Changed { execute: false, faults: faults(prot) });
        Ok(Ok(old))
    }

    /// 見え方の中の `VirtualAlloc(MEM_COMMIT)`。SEC_RESERVE の写像のページを確定し、確定したページはこの見え方で
    /// 求めた権限に、他の見え方 (他のプロセスのものも) ではその見え方の権限にする。
    ///
    /// # 契約
    /// - 拒む: SEC_RESERVE でない写像、大きさ 0、測っていない組 ([`commit_protect`])、書くまで共有の見え方の写したページ、置く途中の kome の失敗なら `Halt`
    /// - 後: 見え方の外にかかる範囲は ERROR_INVALID_ADDRESS (guest/filemap2.golden の reserve.commit_past)、[`commit_protect`] が拒めば ERROR_INVALID_PARAMETER (reserve.commit_copy_view)。他はまだ確定していないページを写像で確定して全てのプロセスの全ての見え方へ置き、範囲をこの見え方で求めた権限にして、範囲の先頭を返す (guest/filemap.golden の reserve.commit・reserve.other.*、guest/filemap2.golden の reserve.commit_*、guest/sharemap.golden の reserve.by_child・child.reserve.by_parent) @test(a_committed_page_appears_in_every_view) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows) @test(sake::guests sharemap::the_default_host_matches_windows)
    fn commit(&mut self, Placed { region, view }: Placed, range: Span<u32>, value: u32) -> Result<Result<u32, WinError>, Halt> {
        let unmeasured = || refused(Kernel32Case::UnmeasuredViewCommit);
        let section = self.section(view.section)?;
        let (backing, views) = (section.backing, section.views);
        if !section.reserve || range.len == 0 {
            return Err(unmeasured());
        }
        let Some(pages) = Pages::covering(range).filter(|pages| pages.within(Span { start: region.base, len: region.len })) else { return Ok(Err(WinError::INVALID_ADDRESS)) };
        let prot = match commit_protect(section.protect, view.kind, value) {
            Reprotect::To(prot) => prot,
            Reprotect::Invalid => return Ok(Err(WinError::INVALID_PARAMETER)),
            Reprotect::Unmeasured => return Err(unmeasured()),
        };
        let everywhere = self.everywhere(view.section);
        if u32::try_from(everywhere.len()).ok() != Some(views) {
            return Err(broken("写像の見え方の数"));
        }
        let mut page = pages.first;
        while page < pages.end {
            let place = Seen { base: region.base, offset: view.offset, len: region.len }.place(page);
            if self.section(view.section)?.committed.contains(&place) {
                if self.copied(view, page)? == Some(true) {
                    return Err(unmeasured());
                }
            } else {
                self.appear(&everywhere, Source { backing, offset: place })?;
                self.sections.get_mut(view.section).ok_or(broken("見え方の写像が無い"))?.committed.insert(place);
            }
            page = page.wrapping_add(PAGE);
        }
        self.set(pages, prot)?;
        Ok(Ok(pages.first))
    }

    /// 全てのプロセスの、写像 `section` の見え方。
    fn everywhere(&self, section: SectionKey) -> Vec<(ProcessId, Placed)> {
        let mut found: Vec<_> = views_of(self.vm.space, section).map(|placed| (self.process, placed)).collect();
        for (process, space) in &self.others {
            found.extend(views_of(space, section).map(|placed| (*process, placed)));
        }
        found
    }

    /// 写像の一つのページ `source` を、見え方 `views` のうちそれを見せるものへ、見え方の権限で置く。
    fn appear(&mut self, views: &[(ProcessId, Placed)], source: Source) -> Result<(), Halt> {
        for (process, Placed { region, view }) in views {
            let Some(base) = (Seen { base: region.base, offset: view.offset, len: region.len }).address_of(source.offset) else { continue };
            let page = Region { base, len: PAGE };
            self.vm.mapper.uncover(*process, page)?;
            // 外した直後の同じ範囲なので、マッピングの数は増えない。
            self.vm.mapper.show(*process, page, source, view.kind.prot())?.map_err(Halt::Exhausted)?;
        }
        Ok(())
    }

    /// 見え方の中の確定したページ `pages` の権限を `prot` にする。
    fn set(&mut self, pages: Pages, prot: Prot) -> Result<(), Halt> {
        self.vm.mapper.protect(Region { base: pages.first, len: pages.len() }, prot)?.map_err(Halt::Exhausted)
    }

    /// 見え方の中の `VirtualFree`。
    ///
    /// # 契約
    /// - 拒む: SEC_RESERVE でない写像の MEM_DECOMMIT なら `Halt`
    /// - 後: 見え方の先頭の MEM_RELEASE と、SEC_RESERVE の写像の見え方の MEM_DECOMMIT は何も変えずに ERROR_INVALID_PARAMETER (guest/filemap.golden の view.virtualfree、guest/filemap2.golden の reserve.decommit) @kani(view_frees_follow_the_measured_table) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
    fn free(&self, view: View, release: bool, at_base: bool) -> Result<WinError, Halt> {
        view_free(release, at_base, self.section(view.section)?.reserve).ok_or(refused(Kernel32Case::UnmeasuredViewFree))
    }
}
